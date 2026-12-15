//! The story rounds 46 to 55 of the Scripts tab's shot scripts (split out of `scripts.rs`,
//! which git keeps under 1 MiB).

use super::*;

// ------------------------------------------------------------- round 46: the fence's shots

/// Where the fence stands by her wagon in the market yard, and where the player stops to talk
/// to her.
pub(super) const FENCE_SPOT: DVec3 = DVec3::new(6.4, 0.0, -1.8);
pub(super) const FENCE_STOP: DVec3 = DVec3::new(5.0, 0.6, -0.9);
pub(super) const FENCE_NAME: &str = "Imke Dunmore";

/// The fence shots' state: when each step was taken (law clock seconds).
#[derive(Resource, Default)]
pub(super) struct FenceShot {
    pub(super) talking: Option<f64>,
    pub(super) asked: Option<f64>,
    pub(super) refused: Option<f64>,
    pub(super) at_stall: Option<f64>,
    pub(super) given: Option<f64>,
    pub(super) back: Option<f64>,
    pub(super) sold: Option<f64>,
    pub(super) panel: Option<f64>,
    pub(super) before: bool,
}

/// The player's pack as the RPG would hold it (SHOT-ONLY: the editor has no RPG): a bolt of
/// cloth lifted from Ilse's stall this morning, a copper pot from Old Bertil on the Bell Road
/// long ago, and bread.
#[derive(Resource)]
pub(super) struct FenceSheet(Value);

/// `editor --headless --size 2560x1440 --shots <dir> --script fence`: round 46's fence, in the
/// law shots' market yard by day. The player crosses the yard to Imke Dunmore's wagon (the
/// fence, a stand-in body and wagon) and asks about the trade; a thief's hands, and she knows
/// them. With the cloth they lifted from Ilse's stall this morning still hot in the Valley she
/// won't trade. They give the cloth back to Ilse for a reward; then Imke buys the old copper
/// pot, the RPG's fence for that one trade. Then the law panel. The RPG is stood in for
/// (SHOT-ONLY): the pack, a fence's price (the RPG's: 0.6 of a sale) and its money.
/// `fence_before`: the same talk with fence.yarn taken out of the scripts: Imke only trades,
/// and nobody in the game buys stolen goods.
pub fn fence_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            if before {
                let _ = std::fs::remove_file(root.join("dialogue/shared/fence.yarn"));
            }
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            // The cloth is in the player's pack now.
            let bolt: Vec<Entity> = world
                .query::<(Entity, &Name)>()
                .iter(world)
                .filter(|(_, n)| n.as_str() == "Bolt of cloth")
                .map(|(e, _)| e)
                .collect();
            for e in bolt {
                world.entity_mut(e).despawn();
            }
            fence_wagon(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 9.5;
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": hour, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        fence_stand_in_rpg(world);
        let _ = call_api(
            world,
            "story.facts",
            json!({"set": {"skill_pickpocket": 30}}),
        );
        // The cloth lifted from Ilse's stall two hours ago, unseen (SHOT-ONLY: as the RPG's
        // theft would have told it).
        let hours = engine_script::quest_world::game_hours(world);
        world
            .resource_mut::<engine_script::bounty::Law>()
            .lifted
            .push(engine_script::bounty::fence::Lifted {
                item: "bolt_of_cloth".into(),
                name: "Bolt of cloth".into(),
                owner: "npc.merchant".into(),
                region: "the Valley".into(),
                hours: hours - 2.0,
                worth: 30,
            });
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(FenceShot {
            before,
            ..Default::default()
        });
        world.resource_mut::<crate::story::StoryTab>().scroll_to = Some("conversation".into());
    };
    // The conversation at the top of the Story tab, the law panel under it.
    let director = std::sync::Arc::new(live_director_at(
        dir.clone(),
        fence_moments(before),
        "conversation",
    ));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(1.0, 2.4, 5.5), FENCE_SPOT + DVec3::Y * 0.8),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..2400 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            fence_drive(w);
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// Imke's wagon, and Imke (a stand-in body, standing by it: not one of NPC AI's).
pub(super) fn fence_wagon(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    film_block(
        world,
        editor,
        "Fence's wagon",
        FENCE_SPOT + DVec3::new(1.5, 0.75, -0.7),
        Vec3::new(1.4, 0.5, 2.6),
        0.35,
        preset(MaterialPreset::WoodPlanks),
    );
    film_block(
        world,
        editor,
        "Fence's wagon load",
        FENCE_SPOT + DVec3::new(1.5, 1.3, -0.9),
        Vec3::new(1.2, 0.6, 1.6),
        0.35,
        StandardMaterial::hex(0x8a7a5a),
    );
    let imke = editor::spawn_with(
        world,
        editor,
        FENCE_NAME.into(),
        vec![(
            "Talk",
            json!({"path": "", "node": "", "tags": ["caravan_master", "merchant"],
                   "verb": "Talk"}),
        )],
        Transform::from_translation(FENCE_SPOT).with_rotation(Quat::from_rotation_y(-0.9)),
    );
    world.spawn((
        Name::new(format!("{FENCE_NAME} (stand-in body)")),
        Transform::from_xyz(0.0, 0.6, 0.0),
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(0x6a4a7a),
        ),
        ChildOf(imke),
    ));
}

/// The RPG's calls the fence's talk makes, stood in for the shot (SHOT-ONLY): the pack
/// (`rpg.describe`), stolen goods taken back by owner (`rpg.confiscate`), chits given
/// (`rpg.give`), and the trade (`rpg.trade`: no screen; with the law's fence trade open, the
/// stolen goods sold at the RPG's fence price, 0.6 of its sale price of 0.35 of their worth).
pub(super) fn fence_stand_in_rpg(world: &mut World) {
    world.insert_resource(FenceSheet(json!({"chits": 12, "stacks": [
        {"item": "bread", "name": "Bread", "count": 2, "value_chits": 2, "stolen_from": null},
        {"item": "bolt_of_cloth", "name": "Bolt of cloth", "count": 1, "value_chits": 30,
         "stolen_from": "npc.merchant"},
        {"item": "copper_pot", "name": "Copper pot", "count": 1, "value_chits": 40,
         "stolen_from": "Old Bertil"}
    ]})));
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.describe", "SHOT-ONLY stand-in", "{}", |w, _| {
        Ok(json!({"belongings": w.resource::<FenceSheet>().0.clone()}))
    });
    apis.register("rpg.confiscate", "SHOT-ONLY stand-in", "{}", |w, args| {
        let owner = args["owner"].clone();
        let mut sheet = w.resource_mut::<FenceSheet>();
        let kept: Vec<Value> = sheet.0["stacks"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|s| {
                s["stolen_from"].is_null() || (!owner.is_null() && s["stolen_from"] != owner)
            })
            .collect();
        sheet.0["stacks"] = json!(kept);
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.give", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut sheet = w.resource_mut::<FenceSheet>();
        let have = sheet.0["chits"].as_u64().unwrap_or(0);
        sheet.0["chits"] = json!(have + args["count"].as_u64().unwrap_or(0));
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.trade", "SHOT-ONLY stand-in", "{}", |w, _| {
        let fencing = w
            .get_resource::<engine_script::bounty::Law>()
            .is_some_and(|l| l.fencing.is_some());
        if !fencing {
            return Ok(json!({"ok": true}));
        }
        let mut sheet = w.resource_mut::<FenceSheet>();
        let stacks = sheet.0["stacks"].as_array().cloned().unwrap_or_default();
        let paid: u64 = stacks
            .iter()
            .filter(|s| !s["stolen_from"].is_null())
            .map(|s| (s["value_chits"].as_f64().unwrap_or(0.0) * 0.35 * 0.6) as u64)
            .sum();
        let kept: Vec<Value> = stacks
            .into_iter()
            .filter(|s| s["stolen_from"].is_null())
            .collect();
        sheet.0["stacks"] = json!(kept);
        let have = sheet.0["chits"].as_u64().unwrap_or(0);
        sheet.0["chits"] = json!(have + paid);
        Ok(json!({"ok": true, "paid": paid}))
    });
}

/// The fence shots' player, a frame at a time: walks from the stall to Imke's wagon (SHOT-ONLY:
/// in the game the player walks), and is put where each talk needs them.
pub(super) fn fence_drive(world: &mut World) {
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.delta_secs_f64());
    let Some(shot) = world.get_resource::<FenceShot>() else {
        return;
    };
    if shot.talking.is_some() || law_clock(world) < 1.0 {
        return;
    }
    let Some(me) = engine_script::quest_world::player(world) else {
        return;
    };
    let Some(p) = world.get::<Transform>(me).map(|t| t.translation) else {
        return;
    };
    let d = DVec3::new(FENCE_STOP.x - p.x, 0.0, FENCE_STOP.z - p.z);
    let step = (1.1 * dt).min(d.length());
    if step > 1e-6
        && let Some(mut t) = world.get_mut::<Transform>(me)
    {
        t.translation += d.normalize() * step;
        t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
    }
}

/// Puts the player at `at`, facing `toward`.
pub(super) fn fence_put_player(world: &mut World, at: DVec3, toward: DVec3) {
    let Some(me) = engine_script::quest_world::player(world) else {
        return;
    };
    let d = DVec3::new(toward.x - at.x, 0.0, toward.z - at.z);
    if let Some(mut t) = world.get_mut::<Transform>(me) {
        *t = Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32));
    }
}

pub(super) fn fence_player_at(world: &mut World) -> DVec3 {
    live_player_at(world).unwrap_or(FENCE_STOP)
}

pub(super) fn ilse_at(world: &mut World) -> DVec3 {
    crate::shots::find(world, "Ilse")
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(DVec3::new(1.0, 0.0, 0.2))
}

/// Two people side on, from the side away from the wagon (or the stall), a little high.
pub(super) fn side_on(p: DVec3, q: DVec3, away_from: DVec3) -> (DVec3, DVec3) {
    let p = DVec3::new(p.x, 0.0, p.z);
    let mut along = DVec3::new(q.x - p.x, 0.0, q.z - p.z);
    if along.length() < 1e-3 {
        along = DVec3::X;
    }
    let along = along.normalize();
    let mid = (p + DVec3::new(q.x, 0.0, q.z)) * 0.5;
    let mut side = DVec3::new(-along.z, 0.0, along.x);
    if side.dot(DVec3::new(away_from.x - mid.x, 0.0, away_from.z - mid.z)) > 0.0 {
        side = -side;
    }
    (mid + side * 3.4 + DVec3::Y * 1.6, mid + DVec3::Y * 0.8)
}

/// Over the player's shoulder to Imke, her wagon behind her.
pub(super) fn fence_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let back = DVec3::new(p.x - FENCE_SPOT.x, 0.0, p.z - FENCE_SPOT.z)
        .try_normalize()
        .unwrap_or(DVec3::NEG_X);
    let side = DVec3::new(-back.z, 0.0, back.x);
    let from = DVec3::new(p.x, 0.0, p.z) + back * 2.0 + side * 1.5 + DVec3::Y * 1.75;
    (from, FENCE_SPOT + DVec3::new(0.5, 0.9, -0.3))
}

/// The player and Ilse across her stall.
pub(super) fn fence_stall_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let i = ilse_at(world);
    let (from, at) = side_on(p, i, LAW_STALL + DVec3::new(0.0, 0.0, -3.0));
    (from + DVec3::Y * 0.4, at)
}

/// Across the yard from the stall to Imke's wagon, the player on their way.
pub(super) fn fence_yard_view(_: &mut World) -> (DVec3, DVec3) {
    (
        DVec3::new(0.2, 2.3, 4.6),
        FENCE_SPOT + DVec3::new(-0.6, 0.8, 0.2),
    )
}

/// The conversation's lines so far (the newest run's).
pub(super) fn fence_said(world: &mut World) -> Vec<String> {
    call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| {
            s["all"].as_array().and_then(|a| a.last()).map(|r| {
                r["lines"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|l| l["text"].as_str().unwrap_or_default().to_string())
                    .collect()
            })
        })
        .unwrap_or_default()
}

/// Opens the shared talk with `who`, and the Story tab on `file`.
pub(super) fn fence_talk(world: &mut World, who: &str, file: &str) {
    let _ = call_api(world, "story.stop", json!({}));
    let _ = call_api(
        world,
        "story.start",
        json!({"path": "dialogue/shared/talk.yarn", "node": "Talk", "owner": who}),
    );
    crate::story::open(world, file);
}

/// The fence shots' moments (round 46).
pub(super) fn fence_moments(before: bool) -> Vec<LiveMoment> {
    let mut moments = vec![
        // Across the yard to the fence's wagon.
        LiveMoment {
            name: if before { "" } else { "r46_00_to_the_fence" },
            when: |w| {
                let p = fence_player_at(w);
                DVec3::new(FENCE_STOP.x - p.x, 0.0, FENCE_STOP.z - p.z).length() < 1.6
                    || law_clock(w) > 12.0
            },
            camera: fence_yard_view,
            layout: film_view_layout,
        },
        // There: her talk, and the Story tab on the fence's file.
        LiveMoment {
            name: "",
            when: |w| {
                let p = fence_player_at(w);
                let there = DVec3::new(FENCE_STOP.x - p.x, 0.0, FENCE_STOP.z - p.z).length() < 0.05;
                if !there && law_clock(w) < 20.0 {
                    return false;
                }
                fence_put_player(w, FENCE_STOP, FENCE_SPOT);
                let file = if w.resource::<FenceShot>().before {
                    "dialogue/shared/talk.yarn"
                } else {
                    "dialogue/shared/fence.yarn"
                };
                fence_talk(w, FENCE_NAME, file);
                let now = law_now(w);
                w.resource_mut::<FenceShot>().talking = Some(now);
                true
            },
            camera: fence_view,
            layout: story_layout,
        },
    ];
    if before {
        moments.push(LiveMoment {
            name: "r46b_01_her_talk",
            when: |w| {
                let now = law_now(w);
                law_options(w) && now - w.resource::<FenceShot>().talking.unwrap_or(now) > 1.5
            },
            camera: fence_view,
            layout: story_layout,
        });
        return moments;
    }
    moments.extend([
        // "I hear you take things off a traveller's hands."
        LiveMoment {
            name: "",
            when: |w| {
                if !choose_option(w, "I hear you take things") {
                    return false;
                }
                let now = law_now(w);
                w.resource_mut::<FenceShot>().asked = Some(now);
                true
            },
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r46_01_who_told_you",
            when: |w| {
                let now = law_now(w);
                law_options(w) && now - w.resource::<FenceShot>().asked.unwrap_or(now) > 1.5
            },
            camera: fence_view,
            layout: story_layout,
        },
        // A thief's word; her terms; then "I've something for you": the cloth is still hot.
        LiveMoment {
            name: "",
            when: |w| choose_option(w, "A thief knows a fence"),
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                if !choose_option(w, "I've something for you") {
                    return false;
                }
                let now = law_now(w);
                w.resource_mut::<FenceShot>().refused = Some(now);
                true
            },
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r46_02_too_hot",
            when: |w| {
                let now = law_now(w);
                let said = fence_said(w)
                    .iter()
                    .any(|l| l.starts_with("Get it out of my sight"));
                (said
                    && law_options(w)
                    && now - w.resource::<FenceShot>().refused.unwrap_or(now) > 1.0)
                    || now - w.resource::<FenceShot>().refused.unwrap_or(now) > 20.0
            },
            camera: fence_view,
            layout: story_layout,
        },
        // To Ilse's stall with her cloth: "I came by something of yours."
        LiveMoment {
            name: "",
            when: |w| {
                let _ = choose_option(w, "Goodbye");
                let i = ilse_at(w);
                let at = DVec3::new(i.x + 0.2, 0.6, i.z + 2.0);
                fence_put_player(w, at, i);
                fence_talk(w, "Ilse", "dialogue/shared/fence.yarn");
                let now = law_now(w);
                w.resource_mut::<FenceShot>().at_stall = Some(now);
                true
            },
            camera: fence_stall_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| choose_option(w, "I came by something of yours"),
            camera: fence_stall_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r46_03_give_it_back",
            when: |w| {
                let now = law_now(w);
                let at = w.resource::<FenceShot>().at_stall.unwrap_or(now);
                (law_options(w)
                    && fence_said(w).iter().any(|l| l.contains("That's mine"))
                    && now - at > 1.5)
                    || now - at > 20.0
            },
            camera: fence_stall_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                if !choose_option(w, "By the road") {
                    return false;
                }
                let now = law_now(w);
                w.resource_mut::<FenceShot>().given = Some(now);
                true
            },
            camera: fence_stall_view,
            layout: story_layout,
        },
        // Back to Imke with only the old pot: she buys it.
        LiveMoment {
            name: "",
            when: |w| {
                let now = law_now(w);
                if now - w.resource::<FenceShot>().given.unwrap_or(now) < 1.5 {
                    return false;
                }
                let _ = choose_option(w, "Goodbye");
                fence_put_player(w, FENCE_STOP, FENCE_SPOT);
                fence_talk(w, FENCE_NAME, "dialogue/shared/fence.yarn");
                w.resource_mut::<FenceShot>().back = Some(now);
                true
            },
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                if !choose_option(w, "I've something for you") {
                    return false;
                }
                let now = law_now(w);
                w.resource_mut::<FenceShot>().sold = Some(now);
                true
            },
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r46_04_sold",
            when: |w| {
                let now = law_now(w);
                let at = w.resource::<FenceShot>().sold.unwrap_or(now);
                let done = w
                    .get_resource::<engine_script::bounty::Law>()
                    .is_some_and(|l| l.fencing.is_none() && l.fences.values().any(|f| f.worth > 0));
                (done && law_options(w) && now - at > 1.0) || now - at > 20.0
            },
            camera: fence_view,
            layout: story_layout,
        },
        // "Goodbye", and the law panel.
        LiveMoment {
            name: "",
            when: |w| {
                if !choose_option(w, "Goodbye") {
                    return false;
                }
                let now = law_now(w);
                w.resource_mut::<FenceShot>().panel = Some(now);
                true
            },
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r46_05_the_law_panel",
            when: |w| {
                let now = law_now(w);
                now - w.resource::<FenceShot>().panel.unwrap_or(now) > 2.0
            },
            camera: fence_view,
            layout: story_layout,
        },
    ]);
    moments
}

// ---------------------------------------------------------------- round 47: the town's dead

/// Where Hal the smith stands in the market yard when he is killed, and where the player stands.
pub(super) const DEAD_AT: DVec3 = DVec3::new(3.0, 0.0, 3.4);
pub(super) const DEAD_PLAYER: DVec3 = DVec3::new(2.2, 0.6, 4.1);
pub(super) const DEAD_NAME: &str = "Hal";

/// The dead shots' times (seconds of the editor's clock) and mode.
#[derive(Resource, Default)]
pub(super) struct DeadShot {
    pub(super) before: bool,
    pub(super) halted: Option<f64>,
    pub(super) paid: Option<f64>,
    pub(super) morning: Option<f64>,
    pub(super) words: Option<f64>,
    pub(super) talked: Option<f64>,
}

/// The player's purse as the RPG would hold it (SHOT-ONLY: the editor has no RPG).
#[derive(Resource)]
pub(super) struct DeadPurse(u64);

/// `editor --headless --size 2560x1440 --shots <dir> --script dead`: round 47, the game's side
/// of NPC AI's town finding its dead, in the law shots' market yard by day. Hal the smith, of
/// Maud and Pip's home, lies dead at the player's hand (SHOT-ONLY: as a fight would end, the
/// stand-in body laid on the cobbles); the villagers find the body and cry murder, the household
/// kneels by it, the watch comes, views the body and stops the player for murder; the player
/// pays Hal's kin the wergild before the watch. The next morning Hal is buried by the shrine, and
/// Maud, mourning, has nothing to say to them. `dead_before`: the same morning as the law played
/// it before this round (run with that build).
pub fn dead_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, true, false);
            stand_in_cell_door(world);
            // Hal the smith, of Maud and Pip's home, and the parish priest by the shrine: NPC
            // AI's residents, with stand-in bodies.
            for (name, id, role, home, hex, at, face) in [
                (
                    DEAD_NAME,
                    "npc.hal",
                    "smith",
                    "town.ward",
                    0x7a5a3a,
                    DEAD_AT,
                    2.4,
                ),
                (
                    "Father Anselm",
                    "npc.priest",
                    "parish priest",
                    "town.manse",
                    0x2e2a30,
                    DVec3::new(5.4, 0.0, -2.4),
                    0.6,
                ),
            ] {
                let r = engine_npc::days::Resident::living(id, role, home, "");
                let e = editor::spawn_with(
                    world,
                    editor,
                    name.into(),
                    vec![("Resident", serde_json::to_value(&r).unwrap_or_default())],
                    Transform::from_translation(at).with_rotation(Quat::from_rotation_y(face)),
                );
                world.spawn((
                    Name::new(format!("{name} (stand-in body)")),
                    Transform::from_xyz(0.0, 0.6, 0.0),
                    MeshRenderer::new(
                        Shape::Capsule {
                            radius: 0.3,
                            height: 1.2,
                            segments: 0,
                        },
                        StandardMaterial::hex(hex),
                    ),
                    ChildOf(e),
                ));
            }
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 9.0;
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": hour, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        dead_stand_in_rpg(world);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(DeadShot {
            before,
            ..Default::default()
        });
        // The killing (SHOT-ONLY: as a fight would end it): the player by Hal, the last blow
        // (a hurt the villagers about can see, as NPC AI sees an assault) and Hal dead at their
        // hand, the stand-in body laid on the cobbles across the camera's view.
        fence_put_player(world, DEAD_PLAYER, DEAD_AT);
        let hal = named_entity(world, DEAD_NAME);
        if let Some(h) = hal
            && let Some(mut t) = world.get_mut::<Transform>(h)
        {
            t.rotation = Quat::IDENTITY;
        }
        if let Some(body) = named_entity(world, &format!("{DEAD_NAME} (stand-in body)"))
            && let Some(mut t) = world.get_mut::<Transform>(body)
        {
            *t = Transform::from_xyz(0.0, 0.3, 0.0).with_rotation(
                Quat::from_rotation_y(std::f32::consts::FRAC_PI_4)
                    * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
            );
        }
        let me = engine_script::quest_world::player(world);
        if let Some(hal) = hal {
            if let Some(mut m) = world.get_resource_mut::<Messages<engine::world::DamageEvent>>() {
                m.write(engine::world::DamageEvent {
                    target: hal,
                    amount: 60.0,
                    kind: engine::world::DamageKind::Slash,
                    point: DEAD_AT + DVec3::Y,
                    impulse: Vec3::ZERO,
                    source: me,
                });
            }
            if let Some(mut m) = world.get_resource_mut::<Messages<engine::world::Died>>() {
                m.write(engine::world::Died {
                    entity: hal,
                    killer: me,
                    cause: engine::world::DamageKind::Slash,
                    point: DEAD_AT + DVec3::Y,
                });
            }
        }
        world.resource_mut::<crate::story::StoryTab>().scroll_to = Some("conversation".into());
    };
    // The conversation at the top of the Story tab, the law panel under it.
    let director = std::sync::Arc::new(live_director_at(
        dir.clone(),
        dead_moments(before),
        "conversation",
    ));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(7.0, 2.6, 8.4), DEAD_AT + DVec3::Y * 0.5),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..3000 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The RPG's purse, stood in for the shot (SHOT-ONLY): what the player carries
/// (`rpg.describe`, chits only) and paying someone (`rpg.pay`).
pub(super) fn dead_stand_in_rpg(world: &mut World) {
    world.insert_resource(DeadPurse(260));
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.describe", "SHOT-ONLY stand-in", "{}", |w, _| {
        Ok(json!({"belongings": {"chits": w.resource::<DeadPurse>().0, "stacks": []}}))
    });
    apis.register("rpg.pay", "SHOT-ONLY stand-in", "{}", |w, args| {
        let n = args["amount"].as_u64().unwrap_or(0);
        let mut purse = w.resource_mut::<DeadPurse>();
        if purse.0 < n {
            return Ok(json!({"ok": false, "why": "Not enough chits."}));
        }
        purse.0 -= n;
        Ok(json!({"ok": true}))
    });
}

/// The body, the player by it and the villagers round it, from across the yard.
pub(super) fn dead_view(_: &mut World) -> (DVec3, DVec3) {
    (
        DEAD_AT + DVec3::new(3.4, 3.2, 4.2),
        DEAD_AT + DVec3::new(-0.4, 0.3, 0.0),
    )
}

/// Close on the body and those kneeling by it.
pub(super) fn dead_close_view(_: &mut World) -> (DVec3, DVec3) {
    (
        DEAD_AT + DVec3::new(2.3, 3.5, 2.9),
        DEAD_AT + DVec3::new(0.0, 0.2, 0.0),
    )
}

/// The shrine against the yard's back wall and the graves beside it.
pub(super) fn dead_shrine_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(10.8, 2.3, 1.6), DVec3::new(6.3, 0.6, -3.9))
}

/// The player and Maud, side on.
pub(super) fn dead_maud_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let m = crate::shots::find(world, "Maud")
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(DEAD_AT);
    side_on(p, m, LAW_SHRINE)
}

/// Where the town's dead stand in the shot's log: NPC AI's bodies, the law's notes.
pub(super) fn dead_log(w: &World, at: &str) {
    let bodies: Vec<String> = w
        .get_resource::<engine_npc::dead::Deaths>()
        .map(|d| {
            d.bodies
                .iter()
                .map(|b| {
                    format!(
                        "{} {}: found {:?}, guard {:?}, viewed {:?}, gone {:?}",
                        b.id,
                        b.cause.name(),
                        b.found.map(|f| f.1),
                        b.guard,
                        b.viewed,
                        b.gone
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let notes = w
        .get_resource::<engine_script::bounty::Law>()
        .map(|l| l.notes.clone())
        .unwrap_or_default();
    engine::core::log::info!(
        "dead shot, {at} ({:.1} s): bodies {bodies:?}; law {notes:?}",
        law_clock(w)
    );
}

/// Whether the law has noted something with `words` in it.
pub(super) fn law_noted(world: &World, words: &str) -> bool {
    world
        .get_resource::<engine_script::bounty::Law>()
        .is_some_and(|l| l.notes.iter().any(|n| n.contains(words)))
}

/// The dead shots' moments (round 47).
pub(super) fn dead_moments(before: bool) -> Vec<LiveMoment> {
    let mut moments = vec![
        // Found: "Murder!", and the household running.
        LiveMoment {
            name: if before { "" } else { "r47_00_murder" },
            when: |w| law_clock(w) > 6.0,
            camera: dead_view,
            layout: film_view_layout,
        },
        // The watch stops them: the Story tab on the watch's file.
        LiveMoment {
            name: "",
            when: |w| {
                let stopped = w
                    .get_resource::<engine_script::bounty::Law>()
                    .is_some_and(|l| l.stop.is_some());
                let clock = law_clock(w);
                if ((clock * 5.0).round() as u64).is_multiple_of(50) {
                    dead_log(w, "waiting for the watch");
                }
                if !stopped && clock < 120.0 {
                    return false;
                }
                dead_log(w, "halt");
                crate::story::open(w, "dialogue/shared/law.yarn");
                let now = law_now(w);
                w.resource_mut::<DeadShot>().halted = Some(now);
                true
            },
            camera: dead_view,
            layout: story_layout,
        },
        LiveMoment {
            name: if before {
                "r47b_01_halt"
            } else {
                "r47_01_halt"
            },
            when: |w| {
                let now = law_now(w);
                let at = w.resource::<DeadShot>().halted.unwrap_or(now);
                (law_options(w) && now - at > 1.5) || now - at > 30.0
            },
            camera: dead_view,
            layout: story_layout,
        },
        // Paid: the wergild to Hal's kin (before this round, the watch's fine).
        LiveMoment {
            name: "",
            when: |w| {
                let before = w.resource::<DeadShot>().before;
                let now = law_now(w);
                let at = w.resource::<DeadShot>().halted.unwrap_or(now);
                let chose = choose_option(
                    w,
                    if before {
                        "I'll pay."
                    } else {
                        "I'll pay the wergild"
                    },
                );
                if !chose && now - at < 40.0 {
                    return false;
                }
                w.resource_mut::<DeadShot>().paid = Some(now);
                true
            },
            camera: dead_view,
            layout: story_layout,
        },
    ];
    if !before {
        moments.extend([
            LiveMoment {
                name: "r47_02_wergild",
                when: |w| {
                    let now = law_now(w);
                    let at = w.resource::<DeadShot>().paid.unwrap_or(now);
                    (law_noted(w, "wergild") && now - at > 3.0) || now - at > 20.0
                },
                camera: dead_view,
                layout: story_layout,
            },
            // The watchman views the body, the household kneeling by it, the ring round it.
            LiveMoment {
                name: "r47_03_the_view",
                when: |w| {
                    let now = law_now(w);
                    let at = w.resource::<DeadShot>().paid.unwrap_or(now);
                    (law_noted(w, "views the body") && now - at > 4.0) || now - at > 90.0
                },
                camera: dead_close_view,
                layout: film_view_layout,
            },
        ]);
    }
    moments.extend([
        // The next morning.
        LiveMoment {
            name: "",
            when: |w| {
                let h = engine_script::quest_world::game_hours(w);
                let day = (h / 24.0).floor();
                let next = (day + 1.0) * 24.0 + 10.5;
                dead_log(w, "the next morning");
                engine_script::quest_world::wait_hours(w, next - h);
                let now = law_now(w);
                w.resource_mut::<DeadShot>().morning = Some(now);
                true
            },
            camera: if before { dead_view } else { dead_shrine_view },
            layout: film_view_layout,
        },
        LiveMoment {
            name: if before {
                "r47b_02_next_morning"
            } else {
                "r47_04_buried"
            },
            when: |w| {
                let now = law_now(w);
                let at = w.resource::<DeadShot>().morning.unwrap_or(now);
                let grave = named_entity(w, &format!("Grave of {DEAD_NAME}")).is_some();
                // The priest's words over the grave, said a moment ago.
                let words = w
                    .get_resource::<engine_script::story::StoryBarks>()
                    .is_some_and(|b| {
                        b.lines
                            .iter()
                            .any(|l| l.text.starts_with("We give you back"))
                    });
                if words && w.resource::<DeadShot>().words.is_none() {
                    w.resource_mut::<DeadShot>().words = Some(now);
                }
                let said = w.resource::<DeadShot>().words;
                (grave && said.is_some_and(|t| now - t > 1.5))
                    || (grave && w.resource::<DeadShot>().before && now - at > 4.0)
                    || now - at > 36.0
            },
            camera: if before { dead_view } else { dead_shrine_view },
            layout: film_view_layout,
        },
    ]);
    if before {
        return moments;
    }
    moments.extend([
        // To Maud's door: she mourns.
        LiveMoment {
            name: "",
            when: |w| {
                let m = crate::shots::find(w, "Maud")
                    .and_then(|e| w.get::<Transform>(e).map(|t| t.translation))
                    .unwrap_or(DEAD_AT);
                let away = DVec3::new(m.x + 1.3, 0.6, m.z + 0.6);
                fence_put_player(w, away, m);
                dead_log(w, "to Maud");
                // The shared talk open: her greeting is dead.yarn's, said through it.
                fence_talk(w, "Maud", "dialogue/shared/talk.yarn");
                let now = law_now(w);
                w.resource_mut::<DeadShot>().talked = Some(now);
                true
            },
            camera: dead_maud_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r47_05_mourning",
            when: |w| {
                let now = law_now(w);
                let at = w.resource::<DeadShot>().talked.unwrap_or(now);
                (!fence_said(w).is_empty() && now - at > 2.0) || now - at > 10.0
            },
            camera: dead_maud_view,
            layout: story_layout,
        },
    ]);
    moments
}

/// Whether the night watchman has asked who goes there (the law's note of it).
pub(super) fn night_asked(world: &World) -> bool {
    world
        .get_resource::<engine_script::bounty::Law>()
        .is_some_and(|l| {
            l.asked.is_some() || l.notes.iter().any(|n| n.contains("asks who goes there"))
        })
}

/// The dark yard from behind the market: the player crossing it, the watch's post and its
/// lanterns beyond.
pub(super) fn law_night_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(-1.5, 2.8, 5.8), DVec3::new(9.5, 0.8, 5.2))
}

/// The sanctuary shots' shrine: a stone altar, a standing stone behind it, two candles.
pub(super) fn law_shrine(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    film_block(
        world,
        editor,
        "Shrine altar",
        LAW_SHRINE + DVec3::new(0.0, 0.45, 0.0),
        Vec3::new(1.5, 0.9, 0.7),
        0.0,
        preset(MaterialPreset::Rock),
    );
    film_block(
        world,
        editor,
        "Shrine standing stone",
        LAW_SHRINE + DVec3::new(0.0, 1.25, -0.6),
        Vec3::new(0.7, 2.5, 0.35),
        0.0,
        preset(MaterialPreset::Rock),
    );
    for (k, x) in [-0.5, 0.5].into_iter().enumerate() {
        editor::spawn_with(
            world,
            editor,
            format!("Shrine candle {k}"),
            vec![(
                "MeshRenderer",
                serde_json::to_value(MeshRenderer::new(
                    Shape::Cuboid {
                        size: [0.08, 0.26, 0.08],
                    },
                    StandardMaterial::hex(0xf2ead2),
                ))
                .unwrap_or_default(),
            )],
            Transform::from_translation(LAW_SHRINE + DVec3::new(x, 1.03, 0.1)),
        );
    }
}

/// From the market side toward the shrine: the player at it, the villagers and the watchman
/// coming.
pub(super) fn law_shrine_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(9.0, 4.2, 6.0), DVec3::new(3.6, 0.7, -2.6))
}

/// Across the yard toward the shrine from where the player walks to: them coming away from it,
/// the watchman and the villagers letting them by.
pub(super) fn law_let_go_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(9.8, 3.4, 11.5), DVec3::new(4.8, 0.7, -1.0))
}

/// The shrine from the stall's side, the player before it.
pub(super) fn law_shrine_close_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(1.2, 2.6, -0.3), DVec3::new(4.3, 0.7, -4.1))
}

/// The player at the shrine and the watchman by them, from the yard's west side.
pub(super) fn law_sanctuary_view(world: &mut World) -> (DVec3, DVec3) {
    let p = live_player_at(world).unwrap_or(LAW_SHRINE_FEET);
    let g = law_guard_at(world).unwrap_or(p + DVec3::new(1.5, 0.0, 1.5));
    let mid = DVec3::new((p.x + g.x) * 0.5, 0.0, (p.z + g.z) * 0.5);
    (
        mid + DVec3::new(-3.4, 2.1, 3.6),
        mid + DVec3::new(0.3, 0.8, -0.5),
    )
}

/// Picks the watchman's option beginning `start` once his options show (true once picked).
pub(super) fn choose_option(w: &mut World, start: &str) -> bool {
    if !law_options(w) {
        return false;
    }
    let options = call_api(w, "story.state", json!({}))
        .map(|s| s["current"]["options"].clone())
        .unwrap_or_default();
    let Some(pick) = options.as_array().and_then(|o| {
        o.iter()
            .position(|t| t.as_str().is_some_and(|t| t.starts_with(start)))
    }) else {
        return false;
    };
    call_api(w, "story.choose", json!({"index": pick + 1})).is_ok()
}

/// The sanctuary shots' charges on the Bell Road (SHOT-ONLY, the clock being stopped): a
/// trespass three days back and a small theft a day after it, the player away since: the next
/// look at the ledger forgets the trespass (2 days), and the theft (3) has most of a day to go.
pub(super) fn law_bell_road_charges(world: &mut World) {
    let now = engine_script::quest_world::game_hours(world);
    let mut law = world.resource_mut::<engine_script::bounty::Law>();
    let r = law.regions.entry("the Bell Road".into()).or_default();
    r.charges = vec![
        engine_script::bounty::Charge {
            crime: "trespass".into(),
            chits: engine_script::bounty::TRESPASS,
            place: "halfbell.bunkroom".into(),
            witness: "Hedda".into(),
            hours: now - 70.0,
            ..Default::default()
        },
        engine_script::bounty::Charge {
            crime: "theft".into(),
            chits: 14,
            place: "halfbell.yard".into(),
            witness: "Old Bertil".into(),
            goods: "Copper pot".into(),
            hours: now - 52.0,
            ..Default::default()
        },
    ];
    r.bounty = engine_script::bounty::TRESPASS + 14;
    r.last_seen = now - 52.0;
    law.checked = f64::NEG_INFINITY;
    law.version += 1;
}

/// Picks "I'll come quietly" once the watchman's options show (true once picked).
pub(super) fn choose_quietly(w: &mut World) -> bool {
    if w.resource::<LawShot>().chose {
        return true;
    }
    if !law_options(w) {
        return false;
    }
    let options = call_api(w, "story.state", json!({}))
        .map(|s| s["current"]["options"].clone())
        .unwrap_or_default();
    let pick = options
        .as_array()
        .and_then(|o| {
            o.iter().position(|t| {
                t.as_str()
                    .is_some_and(|t| t.starts_with("I'll come quietly"))
            })
        })
        .unwrap_or(1);
    let _ = call_api(w, "story.choose", json!({"index": pick + 1}));
    w.resource_mut::<LawShot>().chose = true;
    w.resource_mut::<LawShot>().stopped = Some(law_now(w));
    false
}

/// Across the yard from the market toward the lockup: the player in front, the watchman on
/// his way to the cell.
pub(super) fn law_taken_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(5.0, 4.6, 7.5), DVec3::new(-2.0, 0.6, -1.0))
}

/// The player and the watchman side on, far enough back for the gap between them.
pub(super) fn law_escort_view(world: &mut World) -> (DVec3, DVec3) {
    let (from, at) = law_guard_view(world);
    let p = live_player_at(world).unwrap_or(LAW_PLAYER);
    let g = law_guard_at(world).unwrap_or(LAW_POST);
    let gap = DVec3::new(g.x - p.x, 0.0, g.z - p.z).length();
    let back = (from - at).normalize();
    (at + back * (gap * 0.95).max(4.0), at)
}

/// The cell's front from the yard: its door, the watchman by it, the player coming.
pub(super) fn law_door_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(-2.2, 3.4, 3.4), DVec3::new(-4.4, 0.8, -2.4))
}

/// Through the barred door into the cell, the watchman to one side.
pub(super) fn law_bars_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(-5.3, 2.4, 1.6), DVec3::new(-5.2, 0.7, -4.0))
}

/// The night shots' moments (round 45): the dark yard, the question, the talk, held till
/// morning, let out at first light, the law panel. `before`: the question with no answer.
pub(super) fn night_moments(before: bool) -> Vec<LiveMoment> {
    let mut moments = vec![LiveMoment {
        name: if before { "" } else { "r45_00_after_dark" },
        when: |w| law_clock(w) > 4.6,
        camera: law_night_view,
        layout: film_view_layout,
    }];
    // "Who goes there?" over him (NPC AI's bark), the two face to face.
    let asked = |w: &mut World| {
        let now = law_now(w);
        if w.resource::<LawShot>().asked.is_none() {
            if night_asked(w) {
                w.resource_mut::<LawShot>().asked = Some(now);
            }
            return law_clock(w) > 90.0;
        }
        let since = now - w.resource::<LawShot>().asked.unwrap_or(now);
        (since > 0.7 && guard_barked_lately(w)) || since > 2.0
    };
    if before {
        moments.extend([
            LiveMoment {
                name: "r45b_01_who_goes_there",
                when: asked,
                camera: law_guard_view,
                layout: film_view_layout,
            },
            // The Story tab shown a moment before, as the after shots' panel.
            LiveMoment {
                name: "",
                when: |w| {
                    let now = law_now(w);
                    w.resource_mut::<LawShot>().opened = Some(now);
                    true
                },
                camera: law_guard_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "r45b_02_no_answer",
                when: |w| {
                    let now = law_now(w);
                    now - w.resource::<LawShot>().opened.unwrap_or(now) > 1.5
                },
                camera: law_guard_view,
                layout: story_layout,
            },
            // NPC AI's wait for an answer runs out and he lets them be.
            LiveMoment {
                name: "r45b_03_lets_them_be",
                when: |w| {
                    let now = law_now(w);
                    let since = now - w.resource::<LawShot>().asked.unwrap_or(now);
                    let back = law_guard_at(w).is_some_and(|g| {
                        DVec3::new(g.x - LAW_POST.x, 0.0, g.z - LAW_POST.z).length() < 1.0
                    });
                    (since > 14.0 && back) || since > 40.0
                },
                camera: law_night_view,
                layout: film_view_layout,
            },
        ]);
        return moments;
    }
    moments.extend([
        LiveMoment {
            name: "r45_01_who_goes_there",
            when: asked,
            camera: law_guard_view,
            layout: film_view_layout,
        },
        // The talk in the Story tab (law.yarn `WhoGoesThere`, its options up).
        LiveMoment {
            name: "r45_02_what_to_say",
            when: |w| {
                let now = law_now(w);
                let Some(at) = w.resource::<LawShot>().opened else {
                    crate::story::open(w, "dialogue/shared/law.yarn");
                    w.resource_mut::<LawShot>().opened = Some(now);
                    return false;
                };
                (now - at > 1.5 && law_options(w)) || now - at > 20.0
            },
            camera: law_guard_view,
            layout: story_layout,
        },
        // "That's no business of yours." He holds them till morning: they follow him in.
        LiveMoment {
            name: "",
            when: |w| {
                let picked = choose_option(w, "That's no business");
                let now = law_now(w);
                if picked {
                    let mut shot = w.resource_mut::<LawShot>();
                    shot.kept_up = true;
                    shot.escorted = Some(now);
                }
                picked || now - w.resource::<LawShot>().opened.unwrap_or(now) > 30.0
            },
            camera: law_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r45_03_till_morning",
            when: |w| {
                let shut = w.resource::<CellDoor>().swing < 0.05;
                let locked = escort_leg(w) == Some(engine_script::bounty::Leg::Locked);
                (locked && shut && said_over_head(w, "There."))
                    || law_now(w) - w.resource::<LawShot>().escorted.unwrap_or(0.0) > 150.0
            },
            camera: law_bars_view,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r45_04_first_light",
            when: |w| {
                let now = law_now(w);
                let out = escort_leg(w) == Some(engine_script::bounty::Leg::Released)
                    || w.get_resource::<engine_script::bounty::Law>()
                        .is_some_and(|l| l.notes.iter().any(|n| n.contains("first light")));
                if out && w.resource::<LawShot>().morning.is_none() {
                    w.resource_mut::<LawShot>().morning = Some(now);
                    w.resource_mut::<LawShot>().released = Some(now);
                }
                let since = w.resource::<LawShot>().morning.map_or(0.0, |r| now - r);
                (since > 0.9
                    && w.resource::<CellDoor>().swing > 0.95
                    && said_over_head(w, "Morning."))
                    || since > 4.0
                    || now - w.resource::<LawShot>().escorted.unwrap_or(0.0) > 180.0
            },
            camera: law_door_view,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "",
            when: |_| true,
            camera: law_door_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r45_05_the_law_panel",
            when: |w| {
                let now = law_now(w);
                let Some(at) = w.resource::<LawShot>().panel else {
                    w.resource_mut::<LawShot>().panel = Some(now);
                    return false;
                };
                now - at > 1.0
            },
            camera: law_door_view,
            layout: story_layout,
        },
    ]);
    moments
}

pub(super) fn law_script(
    dir: String,
    before: bool,
    escort: bool,
    sanctuary: bool,
    night: bool,
) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            if before {
                let _ = std::fs::remove_file(root.join("dialogue/shared/law.yarn"));
            }
            law_market(world, editor, &root, sanctuary, night);
            stand_in_cell_door(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = if night { LAW_NIGHT_HOUR } else { 9.5 };
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": hour, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        if night {
            // The light on them, as the RPG would measure it crossing a dark yard without a
            // light (SHOT-ONLY: the editor has no RPG): half a lux, under the moon. And the
            // player is who the world turns on, as in the game (NPC AI's watch asks its focus;
            // the editor's camera is otherwise).
            let cams: Vec<Entity> = world
                .query_filtered::<Entity, With<engine::world::SimulationFocus>>()
                .iter(world)
                .collect();
            for c in cams {
                world
                    .entity_mut(c)
                    .remove::<engine::world::SimulationFocus>();
            }
            if let Some(me) = engine_script::quest_world::player(world) {
                world.entity_mut(me).insert((
                    engine::world::LightOnBody { lux: 0.5 },
                    engine::world::SimulationFocus::default(),
                ));
            }
        }
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            sanctuary,
            night,
            ..Default::default()
        });
        world.resource_mut::<crate::story::StoryTab>().scroll_to = Some("conversation".into());
    };
    let mut moments = vec![
        LiveMoment {
            name: "r42_00_the_market",
            when: |w| law_clock(w) > 14.0,
            camera: law_market_view,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r42_01_stop_thief",
            when: |w| {
                let now = law_now(w);
                if w.resource::<LawShot>().stolen.is_none() {
                    // The player takes the bolt of cloth off the stall: the RPG's theft.
                    let me = engine_script::quest_world::player(w);
                    let bolt: Vec<Entity> = w
                        .query::<(Entity, &Name)>()
                        .iter(w)
                        .filter(|(_, n)| n.as_str() == "Bolt of cloth")
                        .map(|(e, _)| e)
                        .collect();
                    for e in bolt {
                        w.entity_mut(e).despawn();
                    }
                    w.write_message(engine::world::StoryEvent {
                        kind: "crime".into(),
                        actor: me,
                        item: "item.bolt_of_cloth".into(),
                        amount: 1.0,
                        ..Default::default()
                    });
                    w.resource_mut::<LawShot>().stolen = Some(now);
                    return false;
                }
                // A witness's "Thief! Stop, thief!" just shouted.
                let since = now - w.resource::<LawShot>().stolen.unwrap_or(now);
                let shout = w
                    .get_resource::<engine_npc::bark::Barks>()
                    .is_some_and(|b| {
                        b.said.iter().any(|s| {
                            s.line == engine_npc::bark::BarkLine::HueAndCry && now - s.time < 1.5
                        })
                    });
                (shout && since > 0.6) || since > 4.0
            },
            camera: law_hue_view,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r42_02_the_watchman",
            when: law_stopped,
            camera: law_guard_view,
            layout: film_view_layout,
        },
    ];
    if night {
        moments = night_moments(before);
    } else if sanctuary {
        // Round 42's market and theft aren't shot again; the stop is at the shrine.
        moments.truncate(2);
        for m in &mut moments {
            m.name = "";
        }
        moments.extend([
            LiveMoment {
                name: "r44_00_to_the_shrine",
                when: |w| {
                    let now = law_now(w);
                    let there = w
                        .resource::<LawShot>()
                        .at_shrine
                        .is_some_and(|t| now - t > 0.8);
                    let stopped = w
                        .get_resource::<engine_script::bounty::Law>()
                        .is_some_and(|l| l.stop.is_some());
                    let since = now - w.resource::<LawShot>().stolen.unwrap_or(now);
                    there || stopped || since > 15.0
                },
                camera: law_shrine_view,
                layout: film_view_layout,
            },
            // "You can't stay in there forever": the Story tab on the watch's script, its talk
            // at the shrine playing (opened a moment before, as round 42's "what to say").
            LiveMoment {
                name: "r44_01_sanctuary",
                when: |w| {
                    let now = law_now(w);
                    let Some(at) = w.resource::<LawShot>().opened else {
                        if law_stopped(w) {
                            crate::story::open(w, "dialogue/shared/law.yarn");
                            w.resource_mut::<LawShot>().opened = Some(now);
                        }
                        return false;
                    };
                    now - at > 1.5
                },
                camera: law_sanctuary_view,
                layout: story_layout,
            },
            // "I confess. I'll leave the Valley and not come back." The Bell Road's charges are
            // set back on the stopped clock for the panel (SHOT-ONLY).
            LiveMoment {
                name: "",
                when: |w| {
                    if !choose_option(w, "I confess") {
                        return law_now(w) - w.resource::<LawShot>().opened.unwrap_or(0.0) > 30.0;
                    }
                    let now = law_now(w);
                    w.resource_mut::<LawShot>().confessed = Some(now);
                    law_bell_road_charges(w);
                    true
                },
                camera: law_shrine_close_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "r44_02_the_law_panel",
                when: |w| {
                    let now = law_now(w);
                    now - w.resource::<LawShot>().confessed.unwrap_or(now) > 1.5
                },
                camera: law_shrine_close_view,
                layout: story_layout,
            },
            // A day to be gone, and the watch lets them go: they walk off across the yard.
            LiveMoment {
                name: "",
                when: |w| {
                    let now = law_now(w);
                    w.resource_mut::<LawShot>().leaving = Some(now);
                    true
                },
                camera: law_let_go_view,
                layout: film_view_layout,
            },
            LiveMoment {
                name: "r44_03_let_go",
                when: |w| {
                    let now = law_now(w);
                    now - w.resource::<LawShot>().leaving.unwrap_or(now) > 4.0
                },
                camera: law_let_go_view,
                layout: film_view_layout,
            },
        ]);
    } else if escort {
        // Round 42's shots aren't taken again: its moments only move the story on.
        for m in &mut moments {
            m.name = "";
        }
        moments.extend([
            // "I'll come quietly."
            LiveMoment {
                name: "",
                when: |w| choose_quietly(w) && escort_leg(w).is_some(),
                camera: law_taken_view,
                layout: film_view_layout,
            },
            LiveMoment {
                name: "r43_00_taken_in",
                when: |w| {
                    let now = law_now(w);
                    let g = law_guard_at(w);
                    let Some(at) = w.resource::<LawShot>().escorted else {
                        w.resource_mut::<LawShot>().escorted = Some(now);
                        w.resource_mut::<LawShot>().guard_from = g;
                        return false;
                    };
                    // He is on his way: a couple of meters from where he set off.
                    let gone = match (g, w.resource::<LawShot>().guard_from) {
                        (Some(g), Some(from)) => {
                            DVec3::new(g.x - from.x, 0.0, g.z - from.z).length()
                        }
                        _ => 0.0,
                    };
                    // His last shout of the cry gone from over him, before he waits.
                    let leading = escort_leg(w) == Some(engine_script::bounty::Leg::Leading);
                    (gone > 1.8 && now - at > 1.0 && leading && !guard_barked_lately(w))
                        || now - at > 12.0
                },
                camera: law_taken_view,
                layout: film_view_layout,
            },
            LiveMoment {
                name: "r43_01_keep_up",
                when: |w| {
                    let waiting = escort_leg(w) == Some(engine_script::bounty::Leg::Waiting);
                    let since = law_now(w) - w.resource::<LawShot>().escorted.unwrap_or(0.0);
                    (waiting && said_over_head(w, "Keep up")) || since > 40.0
                },
                camera: law_escort_view,
                layout: film_view_layout,
            },
            LiveMoment {
                name: "r43_02_in_you_go",
                when: |w| {
                    // They catch up and follow him from here.
                    w.resource_mut::<LawShot>().kept_up = true;
                    let open = w.resource::<CellDoor>().swing > 0.95;
                    let at = escort_leg(w) == Some(engine_script::bounty::Leg::AtCell);
                    (at && open && said_over_head(w, "In you go"))
                        || law_now(w) - w.resource::<LawShot>().escorted.unwrap_or(0.0) > 120.0
                },
                camera: law_door_view,
                layout: film_view_layout,
            },
            LiveMoment {
                name: "r43_03_locked_in",
                when: |w| {
                    let shut = w.resource::<CellDoor>().swing < 0.05;
                    let locked = escort_leg(w) == Some(engine_script::bounty::Leg::Locked);
                    (locked && shut && said_over_head(w, "That's"))
                        || law_now(w) - w.resource::<LawShot>().escorted.unwrap_or(0.0) > 150.0
                },
                camera: law_bars_view,
                layout: film_view_layout,
            },
            LiveMoment {
                name: "r43_04_let_out",
                when: |w| {
                    let now = law_now(w);
                    let leg = escort_leg(w);
                    let jailed = w
                        .get_resource::<engine_script::bounty::Law>()
                        .is_some_and(|l| {
                            l.regions
                                .values()
                                .any(|r| r.history.iter().any(|h| h.how == "jailed"))
                        });
                    let out = leg == Some(engine_script::bounty::Leg::Released)
                        || (leg.is_none() && jailed);
                    if out && w.resource::<LawShot>().released.is_none() {
                        w.resource_mut::<LawShot>().released = Some(now);
                    }
                    let since = w.resource::<LawShot>().released.map_or(0.0, |r| now - r);
                    (since > 0.9
                        && w.resource::<CellDoor>().swing > 0.95
                        && said_over_head(w, "Up."))
                        || since > 4.0
                        || now - w.resource::<LawShot>().escorted.unwrap_or(0.0) > 180.0
                },
                camera: law_door_view,
                layout: film_view_layout,
            },
            // The Story tab shown first (see round 42's panel shot), on the watch's script.
            LiveMoment {
                name: "",
                when: |w| {
                    crate::story::open(w, "dialogue/shared/law.yarn");
                    true
                },
                camera: law_door_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "r43_05_the_law_panel",
                when: |w| {
                    let now = law_now(w);
                    let Some(at) = w.resource::<LawShot>().panel else {
                        w.resource_mut::<LawShot>().panel = Some(now);
                        return false;
                    };
                    now - at > 1.0
                },
                camera: law_door_view,
                layout: story_layout,
            },
        ]);
    } else if !before {
        moments.extend([
            LiveMoment {
                name: "r42_03_what_to_say",
                when: |w| {
                    let now = law_now(w);
                    let Some(at) = w.resource::<LawShot>().opened else {
                        // The Story tab on the watch's script, its talk playing.
                        crate::story::open(w, "dialogue/shared/law.yarn");
                        w.resource_mut::<LawShot>().opened = Some(now);
                        return false;
                    };
                    now - at > 1.5
                },
                camera: law_guard_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "r42_04_the_lockup",
                when: |w| {
                    if !w.resource::<LawShot>().chose {
                        // "I'll come quietly."
                        let options = call_api(w, "story.state", json!({}))
                            .map(|s| s["current"]["options"].clone())
                            .unwrap_or_default();
                        let pick = options
                            .as_array()
                            .and_then(|o| {
                                o.iter().position(|t| {
                                    t.as_str()
                                        .is_some_and(|t| t.starts_with("I'll come quietly"))
                                })
                            })
                            .unwrap_or(1);
                        let _ = call_api(w, "story.choose", json!({"index": pick + 1}));
                        w.resource_mut::<LawShot>().chose = true;
                        w.resource_mut::<LawShot>().stopped = Some(law_now(w));
                        // Since round 43 he walks them there: they follow.
                        w.resource_mut::<LawShot>().kept_up = true;
                        return false;
                    }
                    let jailed = w
                        .get_resource::<engine_script::bounty::Law>()
                        .is_some_and(|l| {
                            l.regions
                                .values()
                                .any(|r| r.history.iter().any(|h| h.how == "jailed"))
                        });
                    let since = law_now(w) - w.resource::<LawShot>().stopped.unwrap_or(0.0);
                    (jailed && since > 3.0) || since > 30.0
                },
                camera: law_cell_view,
                layout: film_view_layout,
            },
            // The Story tab shown first, so the law panel is laid out where it will be when the
            // shot scrolls to it (scrolled to in the frame the tab came back, it went too far).
            LiveMoment {
                name: "",
                when: |_| true,
                camera: law_cell_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "r42_05_the_law_panel",
                when: |w| {
                    let now = law_now(w);
                    let Some(at) = w.resource::<LawShot>().panel else {
                        w.resource_mut::<LawShot>().panel = Some(now);
                        return false;
                    };
                    now - at > 1.0
                },
                camera: law_cell_view,
                layout: story_layout,
            },
        ]);
    }
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "law"));
    let frames = if escort || sanctuary || night {
        3200
    } else {
        2400
    };
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(9.0, 5.0, 13.5), DVec3::new(1.5, 0.6, 2.5)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..frames {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            if !before || night {
                law_escort_drive(w);
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The cellar under the common room of the floors shots (round 40): inside its walls, from its
/// floor to the underside of the common room's floor.
pub(super) const CELLAR_LO: DVec3 = DVec3::new(-3.2, -2.7, -3.6);
pub(super) const CELLAR_HI: DVec3 = DVec3::new(3.0, -0.3, 0.6);
/// The trap's hole in the common room's floor, with the cellar steps under it (x, z).
pub(super) const TRAP_LO: [f64; 2] = [-3.2, -3.6];
pub(super) const TRAP_HI: [f64; 2] = [-2.0, -1.2];
/// What is taken off for the view of both floors from the front.
pub(super) const FLOORS_FRONT: [&str; 4] = [
    "Common room front wall",
    "Common room front wall east",
    "Common room lintel",
    "Cellar front wall",
];

/// The innkeeper's lines down the cellar steps, for the floors shots only (not the game's).
pub(super) const FLOORS_YARN: &str =
    "// The floors shots (round 40): the innkeeper calls down the cellar steps to the player.
// SHOT-ONLY STAND-IN LINES, written into the shots' own copy of the scripts.
#status:stand_in

title: DownTheStairs
---
_: Is it dead? I heard the casks go over.
Player: Dead. Big as a cat, and twice as rude.
_: Then bring it up here, and mind the third step. It gives.
Player: Hold the lamp over the hole, would you? I can't see the steps.
_: There. Slowly now, and keep it off my clean floor.
Player: Coming up.
===
";

/// `[x0, x1] x [z0, z1]` less the trap's hole: the rectangles round it.
pub(super) fn round_the_trap(x: [f64; 2], z: [f64; 2]) -> Vec<([f64; 2], [f64; 2])> {
    let mut out = vec![
        ([x[0], TRAP_LO[0]], z),
        ([TRAP_HI[0], x[1]], z),
        ([TRAP_LO[0], TRAP_HI[0]], [z[0], TRAP_LO[1]]),
        ([TRAP_LO[0], TRAP_HI[0]], [TRAP_HI[1], z[1]]),
    ];
    out.retain(|(a, b)| a[1] - a[0] > 1e-3 && b[1] - b[0] > 1e-3);
    out
}

/// The entity named `name`.
pub(super) fn named_entity(world: &mut World, name: &str) -> Option<Entity> {
    world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e)
}

/// A cellar under the common room of [`film_room`]: brick walls, a cobbled floor, casks, a lamp,
/// steps down from a trap's hole in the room's floor (and in the ground under it), and its
/// engine_world `Room` (roofed), all solid.
pub(super) fn film_cellar(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    use engine::render::{MeshRef, Shape as RShape};
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    // The courtyard's floor and the valley's grass, with the hole cut out of them.
    for (name, solid) in [("Courtyard floor", true), ("Valley ground", false)] {
        let Some(e) = named_entity(world, name) else {
            continue;
        };
        let Some(t) = world.get::<Transform>(e).map(|t| t.translation) else {
            continue;
        };
        let Some(mr) = world.get::<MeshRenderer>(e).cloned() else {
            continue;
        };
        let MeshRef::Shape(RShape::Plane { size, .. }) = mr.mesh else {
            continue;
        };
        let half = [f64::from(size[0]) * 0.5, f64::from(size[1]) * 0.5];
        world.entity_mut(e).despawn();
        let pieces = round_the_trap(
            [t.x - half[0], t.x + half[0]],
            [t.z - half[1], t.z + half[1]],
        );
        for (k, (xs, zs)) in pieces.into_iter().enumerate() {
            let size = [(xs[1] - xs[0]) as f32, (zs[1] - zs[0]) as f32];
            let mid = DVec3::new((xs[0] + xs[1]) * 0.5, t.y, (zs[0] + zs[1]) * 0.5);
            let mesh = MeshRenderer {
                mesh: MeshRef::Shape(RShape::Plane {
                    size,
                    subdivisions: 1,
                }),
                ..mr.clone()
            };
            let mut parts = vec![(
                "MeshRenderer",
                serde_json::to_value(mesh).unwrap_or_default(),
            )];
            if solid {
                parts.push((
                    "RigidBody",
                    serde_json::to_value(engine::world::physics::RigidBody::fixed())
                        .unwrap_or_default(),
                ));
                parts.push((
                    "Collider",
                    serde_json::to_value(engine::world::physics::Collider::cuboid(Vec3::new(
                        size[0] * 0.5,
                        0.05,
                        size[1] * 0.5,
                    )))
                    .unwrap_or_default(),
                ));
            }
            editor::spawn_with(
                world,
                editor,
                format!("{name} {}", k + 1),
                parts,
                Transform::from_translation(mid),
            );
        }
    }
    // The common room's floor: planks 0.33 m thick over the cellar, the hole at the back.
    if let Some(e) = named_entity(world, "Common room floor") {
        world.entity_mut(e).despawn();
    }
    let floor = round_the_trap([ROOM_LO.x, ROOM_HI.x], [ROOM_LO.z, ROOM_HI.z]);
    for (k, (xs, zs)) in floor.into_iter().enumerate() {
        film_block(
            world,
            editor,
            &format!("Common room floor {}", k + 1),
            DVec3::new((xs[0] + xs[1]) * 0.5, -0.135, (zs[0] + zs[1]) * 0.5),
            Vec3::new((xs[1] - xs[0]) as f32, 0.33, (zs[1] - zs[0]) as f32),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        );
    }
    let (lo, hi, t) = (CELLAR_LO, CELLAR_HI, 0.3);
    let c = (lo + hi) * 0.5;
    let (w, h, d) = (hi.x - lo.x, hi.y - lo.y, hi.z - lo.z);
    let pieces = [
        (
            "Cellar back wall",
            DVec3::new(c.x, c.y, lo.z - t * 0.5),
            Vec3::new((w + 2.0 * t) as f32, h as f32, t as f32),
            MaterialPreset::Brick,
        ),
        (
            "Cellar west wall",
            DVec3::new(lo.x - t * 0.5, c.y, c.z),
            Vec3::new(t as f32, h as f32, d as f32),
            MaterialPreset::Brick,
        ),
        (
            "Cellar east wall",
            DVec3::new(hi.x + t * 0.5, c.y, c.z),
            Vec3::new(t as f32, h as f32, d as f32),
            MaterialPreset::Brick,
        ),
        (
            FLOORS_FRONT[3],
            DVec3::new(c.x, c.y, hi.z + t * 0.5),
            Vec3::new((w + 2.0 * t) as f32, h as f32, t as f32),
            MaterialPreset::Brick,
        ),
        (
            "Cellar floor",
            DVec3::new(c.x, lo.y - 0.05, c.z),
            Vec3::new(w as f32, 0.1, d as f32),
            MaterialPreset::Cobblestone,
        ),
        (
            "Cask 1",
            DVec3::new(2.2, lo.y + 0.4, -2.8),
            Vec3::new(0.8, 0.8, 0.8),
            MaterialPreset::WoodPlanks,
        ),
        (
            "Cask 2",
            DVec3::new(2.3, lo.y + 0.4, -1.8),
            Vec3::new(0.8, 0.8, 0.8),
            MaterialPreset::WoodPlanks,
        ),
        (
            "Cask 3",
            DVec3::new(2.25, lo.y + 1.2, -2.3),
            Vec3::new(0.7, 0.8, 0.7),
            MaterialPreset::WoodPlanks,
        ),
    ];
    for (name, at, size, p) in pieces {
        film_block(world, editor, name, at, size, 0.0, preset(p));
    }
    // The steps, down from the hole's back edge to the cellar floor.
    let n = 9;
    let run = (TRAP_HI[1] - TRAP_LO[1]) / f64::from(n);
    let rise = (0.03 - lo.y) / f64::from(n);
    for k in 0..n {
        let top = 0.03 - rise * f64::from(k + 1);
        let z0 = TRAP_LO[1] + run * f64::from(k);
        film_block(
            world,
            editor,
            &format!("Cellar step {}", k + 1),
            DVec3::new(
                (TRAP_LO[0] + TRAP_HI[0]) * 0.5,
                (top + lo.y) * 0.5,
                z0 + run * 0.5,
            ),
            Vec3::new(
                (TRAP_HI[0] - TRAP_LO[0]) as f32,
                (top - lo.y) as f32,
                run as f32,
            ),
            0.0,
            preset(MaterialPreset::WoodPlanks),
        );
    }
    editor::spawn_with(
        world,
        editor,
        "Room tavern.cellar".into(),
        vec![(
            "Room",
            json!({"name": "tavern.cellar", "indoor": true, "reverb_s": 0.9, "exposure_ev": 0.0,
                   "priority": 1,
                   "boxes": [{"center": [0.0, 0.0, 0.0],
                              "half_extents": [w * 0.5, h * 0.5, d * 0.5]}]}),
        )],
        Transform::from_translation(c),
    );
    editor::spawn_with(
        world,
        editor,
        "Lamp in the cellar".into(),
        vec![(
            "PointLight",
            json!({"color": [1.0, 0.74, 0.45], "intensity_lm": 2200.0, "range": 8.0}),
        )],
        Transform::from_translation(DVec3::new(0.4, hi.y - 0.5, -1.2)),
    );
}

/// The colour of a camera's ball in the overviews: gold a two-shot, blue over the shoulder,
/// green someone alone, anything else white.
pub(super) fn shot_ball_hex(s: &engine_script::film::ShotLog) -> u32 {
    match (s.idiom, s.take, s.who.as_str()) {
        ("talk" | "scene", "asked", "") => 0xf0c040,
        ("talk" | "scene", "single", _) => 0x58d068,
        ("talk" | "scene", _, "") if s.take != "over" => 0xf0c040,
        ("talk" | "scene", _, _) => 0x40c8f0,
        _ => 0xe8e8e8,
    }
}

/// Both floors from the front, their front walls taken off, with a ball where each of the
/// director's cameras stood ([`shot_ball_hex`]): the cut-away view of where the camera was.
pub(super) fn film_floors_section(world: &mut World) -> (DVec3, DVec3) {
    film_lens(world, None);
    // The scene's last line said is no part of the plan: off, so its bubble hides no ball.
    if let Some(mut b) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
        b.lines.clear();
    }
    for name in FLOORS_FRONT {
        if let Some(e) = named_entity(world, name) {
            world.entity_mut(e).remove::<MeshRenderer>();
        }
    }
    // Lit as outdoors, the way the cut-away is seen.
    let rooms: Vec<Entity> = world
        .query_filtered::<Entity, With<engine::world::interior::Room>>()
        .iter(world)
        .collect();
    for e in rooms {
        world
            .entity_mut(e)
            .remove::<engine::world::interior::Room>();
    }
    let shots = world
        .get_resource::<engine_script::film::Filming>()
        .map(|f| f.shots.clone())
        .unwrap_or_default();
    engine::core::log::info!(
        "film floors shots: {}",
        serde_json::to_string(&shots).unwrap_or_default()
    );
    for s in shots {
        let hex = shot_ball_hex(&s);
        let rgb = [
            ((hex >> 16) & 0xff) as f32 / 255.0,
            ((hex >> 8) & 0xff) as f32 / 255.0,
            (hex & 0xff) as f32 / 255.0,
        ];
        let ball = MeshRenderer::new(
            Shape::Sphere {
                radius: 0.26,
                segments: 0,
            },
            StandardMaterial::hex(hex).with_emissive(rgb, 600.0),
        );
        world.spawn((
            Name::new(format!("Camera at {:.1} s", s.t)),
            Transform::from_translation(DVec3::from_array(s.from)),
            ball,
        ));
    }
    (DVec3::new(0.9, -0.1, 8.6), DVec3::new(0.2, -0.35, -1.6))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script film_floors`: a conversation
/// between two floors, filmed (round 40, research §45). Under the common room of the room shots
/// is a cellar, steps down to it from a trap's hole in the floor; the player stands at the foot
/// of the steps, and the innkeeper calls down to them from beside the hole (lines written for
/// these shots only). The director watches as it would any scene played live. Shots of its
/// two-shot, of each of the two speaking, of the film panel's shot list, and of both floors
/// cut away with a ball where each camera stood; the editor quits after the last.
pub fn film_floors_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            let places: Vec<(&str, [f64; 3], f64)> = FILM_PLACES
                .iter()
                .map(|(n, a, r)| match *n {
                    "tavern.cellar" => (*n, [0.0, CELLAR_LO.y, -1.5], 2.6),
                    _ if (a[1] - 0.88).abs() < 1e-9 => (*n, [a[0], 0.0, a[2]], *r),
                    _ => (*n, *a, *r),
                })
                .collect();
            story_courtyard(world, editor, &root, &places);
            let yarn = root.join("dialogue/shots/floors.yarn");
            if let Some(p) = yarn.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            let _ = std::fs::write(&yarn, FLOORS_YARN);
            film_valley(world, editor);
            film_room(world, editor);
            film_cellar(world, editor);
            if let Some(e) = named_entity(world, "Lamp post")
                && let Some(mut t) = world.get_mut::<Transform>(e)
            {
                t.translation = DVec3::new(8.0, 0.0, -6.5);
            }
            // She stands by the hole; the player at the foot of the steps, looking up them.
            // (Stand-ins are capsules centred 0.9 m over their feet.)
            if let Some(e) = named_entity(world, "Innkeeper")
                && let Some(mut t) = world.get_mut::<Transform>(e)
            {
                *t = Transform::from_translation(DVec3::new(-1.45, 0.9, -2.9))
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
            }
            let player = engine_script::quest_world::player(world);
            if let Some(p) = player
                && let Some(mut t) = world.get_mut::<Transform>(p)
            {
                *t = Transform::from_translation(DVec3::new(-2.55, CELLAR_LO.y + 0.9, -0.55));
            }
        }
    };
    let go = |world: &mut World, _: &mut Editor| {
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(0, 18.4)
        });
        world.resource_scope(|_, mut tab: Mut<crate::story::StoryTab>| {
            tab.film_watch = true;
            tab.film_speed = 1.0;
            tab.scroll_to = Some("film panel".into());
        });
        let director = serde_json::from_value(json!({
            "min_shot": 2.5, "activate_after": 0.4, "fov": 45, "talk_m": 2.0,
            "travel_m": 5.5, "establish_secs": 4, "end_secs": 3
        }))
        .unwrap_or_default();
        engine_script::film::watch(world, director);
        let scene = json!({"path": "dialogue/shots/floors", "node": "DownTheStairs",
                           "owner": "Innkeeper"});
        if let Err(e) = call_api(world, "story.scene", scene) {
            engine::core::log::warn!("film floors shots: {e}");
        }
    };
    let moments = vec![
        LiveMoment {
            name: "r40_01_she_calls_down_the_steps",
            when: |w| {
                film_held(w, &["talk", "scene"], 1.2)
                    && film_shot(w).is_some_and(|s| s.who.is_empty())
            },
            camera: film_pose,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r40_02_the_innkeeper_speaks",
            when: |w| {
                film_held(w, &["talk", "scene"], 1.0)
                    && film_shot(w).is_some_and(|s| s.who == "Innkeeper")
            },
            camera: film_pose,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r40_03_the_player_answers",
            when: |w| {
                film_held(w, &["talk", "scene"], 1.0)
                    && film_shot(w).is_some_and(|s| matches!(s.who.as_str(), "Player" | "@player"))
            },
            camera: film_pose,
            layout: film_view_layout,
        },
        LiveMoment {
            name: "r40_04_the_shot_list",
            when: |w| {
                let clock = w
                    .get_resource::<engine_script::film::Filming>()
                    .map_or(0.0, |f| f.clock);
                film_talk_shots(w) >= 5 || clock > 45.0
            },
            camera: film_pose,
            layout: story_layout,
        },
        LiveMoment {
            name: "r40_05_both_floors_cut_away",
            when: |_| true,
            camera: film_floors_section,
            layout: film_view_layout,
        },
    ];
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "film panel"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(-6.0, 9.0, 14.0), DVec3::new(0.7, 1.0, -0.2)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..1600 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// Where the tavern's places stand for the errands shots: the rooms the grey coats search
/// round the courtyard, and the cellar behind the back wall, out of their sight.
pub(super) const ERRAND_PLACES: [(&str, [f64; 3], f64); 11] = [
    ("tavern", [0.0, 0.88, 0.0], 9.0),
    ("tavern.common", [0.0, 0.88, 1.5], 2.6),
    ("tavern.door", [-1.5, 0.88, 6.0], 1.5),
    ("tavern.hearth", [2.6, 0.88, -0.4], 1.5),
    ("tavern.back", [-24.0, 0.88, 24.0], 2.0),
    ("tavern.kitchen", [6.5, 0.88, 2.5], 2.2),
    ("tavern.rooms", [-4.5, 0.88, -0.8], 2.2),
    // Over 10 m (a searcher's sight) from every room they search, even at the ring's edge.
    ("tavern.cellar", [12.5, 0.88, -12.0], 2.4),
    ("tavern.coal_store", [15.5, 0.88, -14.5], 1.4),
    ("river_bank", [18.5, 0.88, -16.5], 3.0),
    ("river_road", [14.0, 0.88, -23.0], 4.0),
];

/// The rooms of [`ERRAND_PLACES`] the errands need (a search goes to each room's floor, and
/// the cellar is where the player hides), as engine_world rooms open to the sky.
pub(super) const ERRAND_ROOMS: [&str; 4] = [
    "tavern.common",
    "tavern.kitchen",
    "tavern.rooms",
    "tavern.cellar",
];

/// The courtyard from above, the door to the cellar behind the wall.
pub(super) const ERRAND_WIDE: (DVec3, DVec3) =
    (DVec3::new(4.5, 13.0, 15.5), DVec3::new(4.0, 0.9, -2.0));

/// The quest's stage now.
pub(super) fn rat_stage(world: &mut World, stage: &str) -> bool {
    world
        .get_resource::<engine_script::story::QuestBook>()
        .and_then(|b| b.runs.get("a_rat_in_the_cellar"))
        .is_some_and(|r| r.active.iter().any(|s| s == stage))
}

/// Someone whose name begins `who` is within `m` of place `id` of [`ERRAND_PLACES`].
pub(super) fn near_errand_place(world: &mut World, who: &str, id: &str, m: f64) -> bool {
    let Some((_, a, _)) = ERRAND_PLACES.iter().find(|(n, _, _)| *n == id) else {
        return false;
    };
    let at = DVec3::new(a[0], a[1], a[2]);
    let mut q = world.query::<(&Name, &Transform)>();
    q.iter(world).any(|(n, t)| {
        n.as_str().starts_with(who)
            && DVec3::new(t.translation.x - at.x, 0.0, t.translation.z - at.z).length() < m
    })
}

/// `editor --headless --size 2560x1440 --shots <dir> --script errands`: the grey coats on NPC
/// AI's errands (round 30, research §35). A Rat in the Cellar is put at the door with Kit's
/// case in hand, and the way where the player hides in the cellar plays live: the wardens at
/// the door, the player gone down, the wardens searching the house room by room on their
/// search errand, and how it ends (they never find you, or they do). Shots as each moment
/// comes; it quits after the last.
pub fn errand_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &ERRAND_PLACES);
            for id in ERRAND_ROOMS {
                let Some((_, a, r)) = ERRAND_PLACES.iter().find(|(n, _, _)| *n == id) else {
                    continue;
                };
                world.spawn((
                    Name::new(format!("Room {id}")),
                    Transform::from_translation(DVec3::new(a[0], a[1], a[2])),
                    engine::world::interior::Room {
                        name: id.to_string(),
                        boxes: vec![engine::world::interior::RoomBox {
                            center: Vec3::new(0.0, 1.5, 0.0),
                            half_extents: Vec3::new(*r as f32, 1.6, *r as f32),
                        }],
                        indoor: false,
                        exposure_ev: 0.0,
                        ..Default::default()
                    },
                ));
            }
        }
    };
    // Kit is dead and his case is yours; the wardens come to the door. Then the way where
    // you hide in the cellar plays live.
    let go = |world: &mut World, _: &mut Editor| {
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        // NPC AI's residents (and so their errands) keep the game's clock: the editor has
        // none, so one stands still at the same evening.
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(0, 18.4)
        });
        for line in [
            "start a_rat_in_the_cellar",
            "set rat_job_taken true",
            "set rat_way \"killed\"",
            "set has_kits_case 1",
            "setstage a_rat_in_the_cellar door",
        ] {
            if let Err(e) = engine_script::quest_play::console(world, line) {
                engine::core::log::warn!("errand shots: {line}: {e}");
            }
        }
    };
    // A few frames on, once the door's steps have run (the grey coats there, their scene
    // begun): Play every path from here, then the hide played live.
    let live = |world: &mut World, _: &mut Editor| {
        world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
            crate::story::play_quest(world, &mut tab, "a_rat_in_the_cellar");
            let ways = tab
                .plays
                .get("a_rat_in_the_cellar")
                .and_then(|r| r["paths"].as_array().cloned())
                .unwrap_or_default();
            let way = ways.iter().position(|p| {
                p["moves"]
                    .as_array()
                    .is_some_and(|m| m.iter().any(|l| l == "hiding ➡ hidden"))
            });
            match way {
                Some(n) => {
                    // From the door, where the console put the quest (not from its start).
                    let moves: Vec<Value> = ways[n]["moves"]
                        .as_array()
                        .map(|m| {
                            m.iter()
                                .skip_while(|l| !l.as_str().is_some_and(|l| l.starts_with("door")))
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                    let r = call_api(
                        world,
                        "story.live",
                        json!({"quest": "a_rat_in_the_cellar", "moves": moves, "speed": 2, "restart": false}),
                    );
                    if let Err(e) = r {
                        engine::core::log::warn!("errand shots: {e}");
                    }
                }
                None => engine::core::log::warn!("errand shots: no way through the hiding"),
            }
            tab.scroll_to = Some("live panel a_rat_in_the_cellar".into());
        });
    };
    let moments = [
        LiveMoment {
            name: "r30_01_the_grey_coats_at_the_door",
            when: |w| said(w, "Grey coat 1", "Take your time."),
            camera: |w| frame_on(w, &["Grey coat"]),
            layout: scene_layout,
        },
        LiveMoment {
            // As the search begins: the wardens go about it while they talk.
            name: "r30_02_down_to_the_cellar_as_they_split_up",
            when: |w| said(w, "Grey coat 1", "Nobody at the door"),
            camera: |_| ERRAND_WIDE,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r30_03_searching_the_rooms",
            when: |w| {
                rat_stage(w, "hiding") && near_errand_place(w, "Grey coat", "tavern.rooms", 1.6)
            },
            camera: |w| frame_people(w, &["Grey coat"], false),
            layout: story_layout,
        },
        LiveMoment {
            name: "r30_04_searching_the_kitchen",
            when: |w| {
                rat_stage(w, "hiding") && near_errand_place(w, "Grey coat", "tavern.kitchen", 1.6)
            },
            camera: |w| frame_people(w, &["Grey coat"], false),
            layout: scene_layout,
        },
        LiveMoment {
            name: "r30_05_how_the_search_ended",
            when: |w| {
                said(w, "Grey coat 1", "Then we're done here.")
                    || said(w, "Grey coat 1", "There you are.")
            },
            camera: |_| ERRAND_WIDE,
            layout: story_layout,
        },
    ];
    let director = std::sync::Arc::new(live_director(dir.clone(), moments.into()));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(ERRAND_WIDE.0, ERRAND_WIDE.1),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(8),
        Step::Do(Box::new(live)),
        Step::Wait(16),
        Step::Shot("r30_00_hiding_way_played_live"),
    ];
    for _ in 0..2400 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// Where the tavern's places stand for the grey coats' last two ways (round 31): the door
/// in front of the courtyard's back wall (z -6, x -7..7), the back yard round the wall's end,
/// the river bank well beyond it, and the road the wardens leave by off to the front left.
pub(super) const GREY_PLACES: [(&str, [f64; 3], f64); 11] = [
    ("tavern", [0.0, 0.88, 0.0], 9.0),
    ("tavern.common", [0.0, 0.88, 1.5], 2.6),
    ("tavern.door", [-1.5, 0.88, 6.0], 1.5),
    ("tavern.hearth", [2.6, 0.88, -0.4], 1.5),
    // Past the wall's west end, 16 m from the door: over the wardens' 12 m watch.
    ("tavern.back", [-10.0, 0.88, -8.0], 2.0),
    ("tavern.kitchen", [6.5, 0.88, 2.5], 2.2),
    ("tavern.rooms", [-4.5, 0.88, -0.8], 2.2),
    ("tavern.cellar", [12.5, 0.88, -12.0], 2.4),
    ("tavern.coal_store", [15.5, 0.88, -14.5], 1.4),
    ("river_bank", [-10.0, 0.88, -36.0], 3.0),
    ("river_road", [-24.0, 0.88, 26.0], 4.0),
];

/// Where a place of [`GREY_PLACES`] is.
pub(super) fn grey_place(id: &str) -> DVec3 {
    GREY_PLACES
        .iter()
        .find(|(n, _, _)| *n == id)
        .map_or(DVec3::ZERO, |(_, a, _)| DVec3::new(a[0], a[1], a[2]))
}

/// Whether the story heard `kind` with `who` (an actor, a target, an item).
pub(super) fn story_heard(world: &mut World, kind: &str, who: &str) -> bool {
    world
        .get_resource::<engine_script::quest_world::StoryWorld>()
        .is_some_and(|w| engine_script::quest_world::has_happened(w, kind, who))
}

/// Grey coat 2 has turned round to the player on the way out.
pub(super) fn looking_back(world: &mut World) -> bool {
    if !story_heard(world, "looked_back", "Grey coat 2") {
        return false;
    }
    let Some(me) = live_player_at(world) else {
        return false;
    };
    let mut q = world.query::<(&Name, &Transform)>();
    let Some(t) = q
        .iter(world)
        .find(|(n, _)| n.as_str() == "Grey coat 2")
        .map(|(_, t)| *t)
    else {
        return false;
    };
    let to = DVec3::new(me.x - t.translation.x, 0.0, me.z - t.translation.z).normalize_or_zero();
    let fwd = (t.rotation * -Vec3::Z)
        .as_dvec3()
        .with_y(0.0)
        .normalize_or_zero();
    fwd.dot(to) > 0.85
}

/// Every grey coat still about is at least `m` from the player.
pub(super) fn grey_coats_off(world: &mut World, m: f64) -> bool {
    let me = live_player_at(world).unwrap_or(OPENING_PLAYER_AT);
    let mut q = world.query::<(&Name, &Transform)>();
    let far: Vec<f64> = q
        .iter(world)
        .filter(|(n, _)| n.as_str().starts_with("Grey coat"))
        .map(|(_, t)| DVec3::new(t.translation.x - me.x, 0.0, t.translation.z - me.z).length())
        .collect();
    !far.is_empty() && far.iter().all(|d| *d >= m)
}

/// From behind the player, over their shoulder onto the grey coats going.
/// High beside the player and `who`, both in view: from the side of the line between them
/// away from the tavern's walls (-x: behind it, nothing is in the way), back as far as they
/// are apart.
pub(super) fn over_player_and(world: &mut World, who: &str) -> (DVec3, DVec3) {
    let me = live_player_at(world).unwrap_or(OPENING_PLAYER_AT);
    let them = {
        let mut q = world.query::<(&Name, &Transform)>();
        q.iter(world)
            .find(|(n, _)| n.as_str() == who)
            .map(|(_, t)| t.translation)
    }
    .unwrap_or_else(|| grey_place("tavern.back"));
    let mid = (me + them) * 0.5;
    let line = DVec3::new(them.x - me.x, 0.0, them.z - me.z);
    let mut side = DVec3::new(-line.z, 0.0, line.x).normalize_or_zero();
    if side.x > 0.0 {
        side = -side;
    }
    let back = line.length() * 0.85 + 7.0;
    engine::core::log::info!("live shots: over the player and {who} round {mid:.1}");
    (
        mid + side * back + DVec3::Y * (back * 0.75),
        DVec3::new(mid.x, 1.0, mid.z),
    )
}

pub(super) fn behind_player_onto_grey_coats(world: &mut World) -> (DVec3, DVec3) {
    let me = live_player_at(world).unwrap_or(OPENING_PLAYER_AT);
    let mut q = world.query::<(&Name, &Transform)>();
    let them: Vec<DVec3> = q
        .iter(world)
        .filter(|(n, _)| n.as_str().starts_with("Grey coat"))
        .map(|(_, t)| t.translation)
        .collect();
    let mid = if them.is_empty() {
        grey_place("river_road")
    } else {
        them.iter().copied().sum::<DVec3>() / them.len() as f64
    };
    let d = DVec3::new(mid.x - me.x, 0.0, mid.z - me.z).normalize_or_zero();
    (me - d * 4.5 + DVec3::Y * 2.6, mid + DVec3::Y * 0.6)
}

/// Shared by the hand-over and run shots: the courtyard with [`GREY_PLACES`], the quest put at
/// the door with Kit's case in hand, then the way whose moves include `through` played live
/// from the door, shot at each of `moments`.
pub(super) fn grey_coat_shots(
    dir: String,
    through: &'static str,
    first: &'static str,
    wide: (DVec3, DVec3),
    moments: Vec<LiveMoment>,
) -> ShotScript {
    grey_coat_shots_in(dir, &GREY_PLACES, through, first, wide, moments)
}

/// [`grey_coat_shots`] with the tavern's places at `places`.
pub(super) fn grey_coat_shots_in(
    dir: String,
    places: &'static [(&'static str, [f64; 3], f64)],
    through: &'static str,
    first: &'static str,
    wide: (DVec3, DVec3),
    moments: Vec<LiveMoment>,
) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, places);
        }
    };
    let go = |world: &mut World, _: &mut Editor| {
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        // NPC AI's residents keep the game's clock: one standing still at the same evening.
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(0, 18.4)
        });
        for line in [
            "start a_rat_in_the_cellar",
            "set rat_job_taken true",
            "set rat_way \"killed\"",
            "set has_kits_case 1",
            "setstage a_rat_in_the_cellar door",
        ] {
            if let Err(e) = engine_script::quest_play::console(world, line) {
                engine::core::log::warn!("grey coat shots: {line}: {e}");
            }
        }
    };
    let live = move |world: &mut World, _: &mut Editor| {
        world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
            crate::story::play_quest(world, &mut tab, "a_rat_in_the_cellar");
            let ways = tab
                .plays
                .get("a_rat_in_the_cellar")
                .and_then(|r| r["paths"].as_array().cloned())
                .unwrap_or_default();
            let way = ways.iter().position(|p| {
                p["moves"]
                    .as_array()
                    .is_some_and(|m| m.iter().any(|l| l == through))
            });
            match way {
                Some(n) => {
                    let moves: Vec<Value> = ways[n]["moves"]
                        .as_array()
                        .map(|m| {
                            m.iter()
                                .skip_while(|l| !l.as_str().is_some_and(|l| l.starts_with("door")))
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                    let r = call_api(
                        world,
                        "story.live",
                        json!({"quest": "a_rat_in_the_cellar", "moves": moves, "speed": 1, "restart": false}),
                    );
                    if let Err(e) = r {
                        engine::core::log::warn!("grey coat shots: {e}");
                    }
                }
                None => engine::core::log::warn!("grey coat shots: no way with {through}"),
            }
            tab.scroll_to = Some("live panel a_rat_in_the_cellar".into());
        });
    };
    let director = std::sync::Arc::new(live_director(dir.clone(), moments));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(wide.0, wide.1),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(8),
        Step::Do(Box::new(live)),
        Step::Wait(16),
        Step::Shot(first),
    ];
    for _ in 0..2400 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script hand_over`: the grey coats'
/// hand-over way (round 31, research §36). The player hands Kit's case over at the door; the
/// wardens thank them and leave down the road, one stopping to look back; they stay in the
/// world while the camera sees them, and go only once it has turned away (`leave`).
pub fn hand_over_shots(dir: String) -> ShotScript {
    let wide = (DVec3::new(6.0, 9.0, 18.0), DVec3::new(-4.0, 0.9, 8.0));
    let moments = vec![
        LiveMoment {
            name: "r31_01_the_case_handed_over",
            when: |w| said(w, "Grey coat 1", "Thank you."),
            camera: |w| frame_on(w, &["Grey coat"]),
            layout: scene_layout,
        },
        LiveMoment {
            name: "r31_02_one_of_them_looks_back",
            when: looking_back,
            camera: |w| frame_on(w, &["Grey coat"]),
            layout: scene_layout,
        },
        // Over the player's shoulder down the road, so both stay in sight as they go.
        LiveMoment {
            name: "",
            when: |_| true,
            camera: behind_player_onto_grey_coats,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r31_03_walking_off_down_the_road",
            when: |w| grey_coats_off(w, 11.0),
            camera: behind_player_onto_grey_coats,
            layout: scene_layout,
        },
        // The camera turns back to the tavern: nobody sees them now.
        LiveMoment {
            name: "",
            when: |_| true,
            camera: |_| (DVec3::new(3.0, 3.5, 11.0), DVec3::new(2.0, 0.9, -2.0)),
            layout: scene_layout,
        },
        LiveMoment {
            name: "r31_04_gone_where_nobody_saw",
            when: |w| story_heard(w, "left", "wardens.leave"),
            camera: |_| (DVec3::new(4.0, 6.0, 4.0), grey_place("river_road")),
            layout: story_layout,
        },
    ];
    grey_coat_shots(
        dir,
        "door ➡ handed",
        "r31_00_hand_over_way_played_live",
        wide,
        moments,
    )
}

/// `editor --headless --size 2560x1440 --shots <dir> --script run_away`: the grey coats' run
/// way (round 31, research §36). The player slips round behind the tavern while the wardens
/// wait at the door; they watch for the player (`watch`), and after a few seconds one runs
/// round the back (an errand with `after`) and finds nobody: the player is off towards the
/// river, too far for them to see.
pub fn run_away_shots(dir: String) -> ShotScript {
    let wide = (DVec3::new(16.0, 18.0, 6.0), DVec3::new(-3.0, 0.9, -8.0));
    let moments = vec![
        LiveMoment {
            name: "r31_06_out_the_back_while_they_wait",
            when: |w| rat_stage(w, "ran"),
            camera: |_| (DVec3::new(16.0, 18.0, 6.0), DVec3::new(-3.0, 0.9, -8.0)),
            layout: story_layout,
        },
        // High on the open side, over both: the one round the back and the player beyond.
        LiveMoment {
            name: "r31_07_one_comes_round_the_back",
            when: |w| {
                let back = grey_place("tavern.back");
                let mut q = w.query::<(&Name, &Transform)>();
                q.iter(w).any(|(n, t)| {
                    n.as_str() == "Grey coat 2"
                        && DVec3::new(t.translation.x - back.x, 0.0, t.translation.z - back.z)
                            .length()
                            < 3.0
                })
            },
            camera: |w| over_player_and(w, "Grey coat 2"),
            layout: scene_layout,
        },
        // From behind the player at the river, back at the tavern: nobody saw them go.
        LiveMoment {
            name: "r31_08_away_unseen",
            when: |w| rat_stage(w, "fire") || rat_stage(w, "road") || rat_stage(w, "found"),
            camera: |w| {
                let me = live_player_at(w).unwrap_or(OPENING_PLAYER_AT);
                let back = grey_place("tavern.back");
                let away = DVec3::new(me.x - back.x, 0.0, me.z - back.z).normalize_or_zero();
                let side = DVec3::new(-away.z, 0.0, away.x);
                (
                    me + away * 6.0 + side * 2.0 + DVec3::Y * 3.2,
                    back.lerp(me, 0.35) + DVec3::Y * 1.0,
                )
            },
            layout: scene_layout,
        },
    ];
    grey_coat_shots(
        dir,
        "ran ➡ fire",
        "r31_05_run_way_played_live",
        wide,
        moments,
    )
}

/// The live run keeping out of sight now (sneak.rs): (of a watch still to begin, waiting for
/// them to look away, plans so far).
pub(super) fn sneaking(world: &World) -> Option<(bool, bool, u32)> {
    let run = world.get_resource::<engine_script::live::LiveRun>()?;
    let sn = run.sneak.as_ref()?;
    (sn.plans > 0).then_some((
        sn.ahead.is_some(),
        sn.held.is_some() && !sn.gave_up,
        sn.plans,
    ))
}

/// The live run noted `text` at least `secs` ago (game seconds of the run).
pub(super) fn noted_since(world: &World, text: &str, secs: f64) -> bool {
    world
        .get_resource::<engine_script::live::LiveRun>()
        .is_some_and(|r| {
            r.log
                .iter()
                .rev()
                .find(|l| l.text.contains(text))
                .is_some_and(|l| r.clock - l.t >= secs)
        })
}

/// High over the courtyard's back wall, looking down on both sides of it: the wardens' sight
/// in the courtyard and the way round behind the wall.
pub(super) fn over_the_back(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(7.0, 27.0, -17.0), DVec3::new(2.0, 0.9, -2.5))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script sneak`: the run out the back of
/// A Rat in the Cellar played live (round 34, research §39) in the sweep's courtyard. The
/// player keeps out of the wardens' sight: round the end of the back wall to the back, out of
/// the sight they will watch with once the player is there (a live run used to walk straight,
/// through the wall), then on to the river. The way round is drawn green with the sight
/// overlay (yellow while it waits for someone to look away). Run it from the repository's root.
pub fn sneak_shots(dir: String) -> ShotScript {
    let wide = (DVec3::new(7.0, 27.0, -17.0), DVec3::new(2.0, 0.9, -2.5));
    let moments = vec![
        LiveMoment {
            name: "r34_01_round_the_wall_out_of_their_sight",
            when: |w| {
                sneaking(w).is_some_and(|(ahead, _, _)| ahead)
                    && noted_since(w, "keeps out of sight of", 7.0)
            },
            camera: over_the_back,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r34_02_round_the_back_unseen",
            when: |w| rat_stage(w, "ran") || rat_stage(w, "found") || rat_stage(w, "fire"),
            camera: over_the_back,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r34_03_on_to_the_river",
            when: |w| {
                rat_stage(w, "ran") && noted_since(w, "keeps out of sight of", 4.0)
                    || rat_stage(w, "fire")
                    || rat_stage(w, "found")
            },
            camera: over_the_back,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r34_04_away_unseen",
            when: |w| rat_stage(w, "fire") || rat_stage(w, "road") || rat_stage(w, "found"),
            camera: over_the_back,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r34_05_what_the_run_did",
            when: |_| true,
            camera: over_the_back,
            layout: story_layout,
        },
    ];
    grey_coat_shots_in(
        dir,
        &FILM_PLACES,
        "ran ➡ fire",
        "r34_00_out_the_back",
        wide,
        moments,
    )
}

/// The Valley opening laid out round the starter courtyard for the film shots: the tavern in
/// the courtyard as for the live shots, the farm and its fold off to the west, and the Bell
/// Road running south past Halfbell to the Burnt Mill (the real Valley is kilometres across;
/// the live run would put the player there at each cut, and there is nothing to film between).
pub(super) const FILM_PLACES: [(&str, [f64; 3], f64); 30] = [
    ("farm", [-34.0, 0.88, 26.0], 10.0),
    ("sheepfold", [-46.0, 0.88, 38.0], 6.0),
    ("village", [-18.0, 0.88, 12.0], 6.0),
    ("village_well", [-18.0, 0.88, 12.0], 2.0),
    ("tavern", [0.0, 0.88, 0.0], 9.0),
    ("tavern.common", [0.0, 0.88, 1.0], 6.0),
    ("tavern.door", [-1.5, 0.88, 6.0], 1.5),
    ("tavern.hearth", [2.6, 0.88, -0.4], 1.5),
    // Behind the courtyard's back wall, as the game's tavern walls hide its back from the door
    // (in front of the wall, the wardens at the door saw the run out the back at once).
    ("tavern.back", [1.0, 0.88, -9.0], 2.0),
    ("tavern.kitchen", [6.5, 0.88, 2.5], 2.0),
    ("tavern.rooms", [0.0, 3.6, 0.0], 5.0),
    ("tavern.cellar", [9.5, 0.88, -2.0], 2.5),
    ("tavern.coal_store", [11.0, 0.88, -5.0], 1.4),
    ("river_bank", [13.0, 0.88, -10.0], 3.0),
    ("river_road", [9.0, 0.88, -18.0], 4.0),
    ("ditch", [24.0, 0.88, -36.0], 3.0),
    ("halfbell", [10.0, 0.88, -52.0], 10.0),
    ("halfbell.yard", [6.0, 0.88, -52.0], 5.0),
    ("halfbell.common", [16.0, 0.88, -53.0], 3.0),
    ("halfbell.stable", [5.0, 0.88, -46.0], 3.0),
    ("halfbell.bunks", [16.0, 0.88, -58.0], 2.0),
    ("bell_road", [30.0, 0.88, -72.0], 12.0),
    ("burnt_mill", [46.0, 0.88, -94.0], 10.0),
    ("mill.trough", [39.0, 0.88, -86.0], 2.0),
    ("mill.yard", [44.0, 0.88, -93.0], 5.0),
    ("mill.wheelhouse", [53.0, 0.88, -97.0], 3.0),
    ("mill.floor", [49.0, 3.6, -95.0], 3.0),
    ("mill.cellar", [49.0, 0.88, -96.0], 3.0),
    ("bell_road_south", [64.0, 0.88, -122.0], 8.0),
    ("woodline", [-60.0, 0.88, -40.0], 12.0),
];

/// What the film's director is shooting now.
pub(super) fn film_shot(world: &World) -> Option<engine_script::film::ShotLog> {
    world
        .get_resource::<engine_script::film::Filming>()
        .and_then(engine_script::film::Filming::shot_now)
}

/// The film's shot is `idioms`' (any of them) and has been held `secs`.
pub(super) fn film_held(world: &World, idioms: &[&str], secs: f64) -> bool {
    let clock = world
        .get_resource::<engine_script::film::Filming>()
        .map_or(0.0, |f| f.clock);
    film_shot(world).is_some_and(|s| idioms.contains(&s.idiom) && clock - s.t >= secs)
}

/// Where the film's camera is: the scene view looks through it, and through its lens.
pub(super) fn film_pose(world: &mut World) -> (DVec3, DVec3) {
    let shot = film_shot(world);
    film_lens(world, shot.as_ref().map(|s| s.fov));
    shot.map_or(
        (DVec3::new(-30.0, 14.0, 40.0), DVec3::new(-40.0, 0.9, 30.0)),
        |s| (DVec3::from_array(s.from), DVec3::from_array(s.at)),
    )
}

/// The scene view's lens: a film shot's (vertical degrees), or (`None`) the editor's own.
pub(super) fn film_lens(world: &mut World, fov: Option<f64>) {
    let views: Vec<Entity> = world
        .query_filtered::<Entity, With<crate::camera::EditorCamera>>()
        .iter(world)
        .collect();
    let own = match Projection::default() {
        Projection::Perspective { fov_y_deg, .. } => fov_y_deg,
        _ => 65.0,
    };
    for e in views {
        if let Some(mut c) = world.get_mut::<Camera>(e)
            && let Projection::Perspective { near, .. } = c.projection
        {
            c.projection = Projection::Perspective {
                fov_y_deg: fov.map_or(own, |f| f as f32),
                near,
            };
        }
    }
}

/// The conversation and speaker of the first over-the-shoulder shot taken.
pub(super) static FILM_FIRST_OTS: std::sync::Mutex<Option<(u64, String, i8)>> =
    std::sync::Mutex::new(None);

/// A block of the miniature valley: a box of `size` at `at` (its middle), solid so that the
/// director's clear shots go round it.
pub(super) fn film_block(
    world: &mut World,
    editor: &mut Editor,
    name: &str,
    at: DVec3,
    size: Vec3,
    yaw: f32,
    material: StandardMaterial,
) {
    let mesh = MeshRenderer::new(
        Shape::Cuboid {
            size: size.to_array(),
        },
        material,
    );
    editor::spawn_with(
        world,
        editor,
        name.into(),
        vec![
            (
                "MeshRenderer",
                serde_json::to_value(mesh).unwrap_or_default(),
            ),
            (
                "RigidBody",
                serde_json::to_value(engine::world::physics::RigidBody::fixed())
                    .unwrap_or_default(),
            ),
            (
                "Collider",
                serde_json::to_value(engine::world::physics::Collider::cuboid(size * 0.5))
                    .unwrap_or_default(),
            ),
        ],
        Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)),
    );
}

/// The miniature valley round the courtyard: grass to the horizon, the farmhouse and the
/// fold's fence, the roads, Halfbell's inn and stable, the Burnt Mill's black walls.
pub(super) fn film_valley(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    let ground = MeshRenderer::new(
        Shape::Plane {
            size: [420.0, 420.0],
            subdivisions: 1,
        },
        preset(MaterialPreset::Grass),
    );
    editor::spawn_with(
        world,
        editor,
        "Valley ground".into(),
        vec![(
            "MeshRenderer",
            serde_json::to_value(ground).unwrap_or_default(),
        )],
        Transform::from_translation(DVec3::new(10.0, -0.03, -40.0)),
    );
    // Roads: from the courtyard down to the river road, on past Halfbell and the mill.
    let road = [
        (DVec3::new(-26.0, 0.0, 19.0), DVec3::new(-6.0, 0.0, 6.0)),
        (DVec3::new(9.0, 0.0, -18.0), DVec3::new(9.0, 0.0, -48.0)),
        (DVec3::new(12.0, 0.0, -56.0), DVec3::new(39.0, 0.0, -86.0)),
        (DVec3::new(48.0, 0.0, -100.0), DVec3::new(64.0, 0.0, -122.0)),
    ];
    for (i, (a, b)) in road.into_iter().enumerate() {
        let d = b - a;
        let mid = (a + b) * 0.5;
        let yaw = (d.x).atan2(d.z) as f32;
        let strip = MeshRenderer::new(
            Shape::Cuboid {
                size: [3.2, 0.04, d.length() as f32],
            },
            preset(MaterialPreset::Gravel),
        );
        editor::spawn_with(
            world,
            editor,
            format!("Road {}", i + 1),
            vec![(
                "MeshRenderer",
                serde_json::to_value(strip).unwrap_or_default(),
            )],
            Transform::from_translation(mid + DVec3::Y * 0.0)
                .with_rotation(Quat::from_rotation_y(yaw)),
        );
    }
    let fold = DVec3::new(-46.0, 0.0, 38.0);
    for (k, (off, len, yaw)) in [
        (DVec3::new(0.0, 0.5, -5.0), 10.0, 0.0),
        (DVec3::new(0.0, 0.5, 5.0), 10.0, 0.0),
        (
            DVec3::new(-5.0, 0.5, 0.0),
            10.0,
            std::f32::consts::FRAC_PI_2,
        ),
        (DVec3::new(5.0, 0.5, -2.5), 5.0, std::f32::consts::FRAC_PI_2),
    ]
    .into_iter()
    .enumerate()
    {
        film_block(
            world,
            editor,
            &format!("Fold fence {}", k + 1),
            fold + off,
            Vec3::new(len, 1.0, 0.2),
            yaw,
            preset(MaterialPreset::WoodPlanks),
        );
    }
    let blocks = [
        (
            "Farmhouse",
            DVec3::new(-38.0, 2.0, 18.0),
            Vec3::new(7.0, 4.0, 5.0),
            0.3,
            MaterialPreset::Plaster,
        ),
        (
            "Farmhouse roof",
            DVec3::new(-38.0, 4.4, 18.0),
            Vec3::new(7.6, 0.8, 5.6),
            0.3,
            MaterialPreset::Bark,
        ),
        (
            "Halfbell inn",
            DVec3::new(19.0, 2.5, -53.0),
            Vec3::new(6.0, 5.0, 9.0),
            0.0,
            MaterialPreset::Plaster,
        ),
        (
            "Halfbell roof",
            DVec3::new(19.0, 5.4, -53.0),
            Vec3::new(6.6, 0.8, 9.6),
            0.0,
            MaterialPreset::Bark,
        ),
        (
            "Halfbell stable",
            DVec3::new(2.0, 1.6, -44.0),
            Vec3::new(5.0, 3.2, 4.0),
            0.0,
            MaterialPreset::WoodPlanks,
        ),
        (
            "Mill walls",
            DVec3::new(51.0, 3.0, -96.0),
            Vec3::new(7.0, 6.0, 6.0),
            0.4,
            MaterialPreset::Bark,
        ),
        (
            "Mill wheelhouse",
            DVec3::new(56.0, 1.8, -99.0),
            Vec3::new(3.0, 3.6, 3.0),
            0.4,
            MaterialPreset::Rock,
        ),
        (
            "Mill trough",
            DVec3::new(39.0, 0.4, -84.0),
            Vec3::new(2.4, 0.8, 0.9),
            0.2,
            MaterialPreset::WoodPlanks,
        ),
    ];
    for (name, at, size, yaw, p) in blocks {
        film_block(world, editor, name, at, size, yaw, preset(p));
    }
    // What the Bell Road's ways use at the mill (as the game's own props).
    editor::spawn_with(
        world,
        editor,
        "Wheel beam".into(),
        vec![(
            "Interactable",
            json!({"verb": "Use", "reach_m": 2.0, "offset": [0.0, 1.0, 0.0], "enabled": true}),
        )],
        Transform::from_translation(DVec3::new(53.0, 0.88, -97.0)),
    );
}

/// `editor --headless --size 2560x1440 --shots <dir> --script film`: the Valley opening filmed
/// as it is played (story.film, round 32, research §37). The three quests are played live one
/// after the other in a miniature valley round the courtyard, and the director picks the
/// shots; the scene view looks through its camera (🎥 Watch). Shots are taken as the director
/// takes each kind of shot, and the editor quits after the last, on the film's shot list.
/// The film's miniature valley round the courtyard, the player at the farm where the wolves
/// come at dawn (`--script film`, `--script film_from`).
pub(super) fn film_scene(world: &mut World, editor: &mut Editor, root: &std::path::Path) {
    story_courtyard(world, editor, root, &FILM_PLACES);
    film_valley(world, editor);
    // The courtyard's lamp post stands in the common room the conversations are filmed in:
    // over by the wall instead.
    let lamp: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| n.as_str() == "Lamp post")
        .map(|(e, _)| e)
        .collect();
    for e in lamp {
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            t.translation = DVec3::new(6.4, 0.0, -5.2);
        }
    }
    let me = live_player_at(world);
    let player = engine_script::quest_world::player(world);
    if let (Some(_), Some(p)) = (me, player)
        && let Some(mut t) = world.get_mut::<Transform>(p)
    {
        t.translation = DVec3::new(-30.0, 0.88, 24.0);
    }
}

/// Films the opening at 2× from part `from` (the parts before brought through first when
/// `catch_up`), on a June evening's clock standing still past the hour the courier comes
/// (18:00; a clock that doesn't move can't be waited on).
pub(super) fn film_go(world: &mut World, from: usize, catch_up: bool) {
    let sky = world
        .resource::<TypeRegistry>()
        .resource("Sky")
        .map(|r| r.patch);
    if let Some(patch) = sky {
        let _ = patch(
            world,
            json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
        );
    }
    world.insert_resource(engine::world::GameClock {
        timescale: 0.0,
        first_day_of_year: 165.0,
        ..engine::world::GameClock::at(0, 18.4)
    });
    *FILM_FIRST_OTS.lock().unwrap() = None;
    world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
        tab.film_watch = true;
        tab.film_speed = 2.0;
        tab.scroll_to = Some("film panel".into());
        let args = json!({"film": "opening", "speed": 2, "from": from, "catch_up": catch_up});
        if let Err(e) = call_api(world, "story.film", args) {
            engine::core::log::warn!("film shots: {e}");
        }
    });
}

/// Round 39: the Valley opening filmed from the Bell Road (`--film-from 2` in the RPG). The
/// rat in the cellar and the wolves at dawn are brought through at once first (`catch_up`), so
/// the Bell Road plays as the rat leaves the story; without (`catch_up` false, as before) it
/// plays on a story where the cellar never happened.
pub fn film_from_shots(dir: String, catch_up: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| film_scene(world, editor, &root)
    };
    let go = move |world: &mut World, _: &mut Editor| film_go(world, 2, catch_up);
    let mut moments = vec![LiveMoment {
        name: if catch_up {
            "r39_01_the_parts_before_brought_through"
        } else {
            "r39_00_before_the_cellar_never_happened"
        },
        // A moment after the Bell Road begins (by itself, or started for the film).
        when: |w| {
            w.get_resource::<engine_script::film::Filming>()
                .is_some_and(|f| {
                    f.playing
                        && f.log.iter().any(|(t, l)| {
                            l.starts_with("part 3: the_bell_road (") && f.clock > t + 1.5
                        })
                })
                && film_shot(w).is_some()
        },
        camera: film_pose,
        layout: story_layout,
    }];
    if catch_up {
        moments.extend([
            LiveMoment {
                name: "r39_02_on_the_bell_road",
                when: |w| {
                    film_held(w, &["establish"], 1.5)
                        && film_shot(w).is_some_and(|s| s.who == "halfbell")
                },
                camera: film_pose,
                layout: scene_layout,
            },
            LiveMoment {
                name: "r39_03_at_the_burnt_mill",
                when: |w| {
                    film_held(w, &["talk", "scene", "fight", "moment"], 1.2)
                        && live_player_at(w).is_some_and(|p| p.z < -78.0)
                },
                camera: film_pose,
                layout: scene_layout,
            },
            LiveMoment {
                name: "r39_04_the_shot_list",
                when: |w| {
                    w.get_resource::<engine_script::film::Filming>()
                        .is_some_and(|f| f.ended || f.failure.is_some())
                },
                camera: film_pose,
                layout: story_layout,
            },
        ]);
    }
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "film panel"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(-20.0, 16.0, 46.0), DVec3::new(-38.0, 0.9, 28.0)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
    ];
    for _ in 0..2400 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

pub fn film_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| film_scene(world, editor, &root)
    };
    let go = |world: &mut World, _: &mut Editor| film_go(world, 0, true);
    let moments = vec![
        LiveMoment {
            name: "r32_01_going_for_a_wolf",
            when: |w| film_held(w, &["fight"], 0.8),
            camera: film_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r32_02_arriving",
            when: |w| film_held(w, &["establish"], 1.2),
            camera: film_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r32_03_a_conversation_opens",
            when: |w| {
                film_held(w, &["talk", "scene"], 1.2)
                    && film_shot(w).is_some_and(|s| s.who.is_empty())
            },
            camera: film_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r32_04_over_the_shoulder",
            when: |w| {
                let Some(s) = film_shot(w) else {
                    return false;
                };
                let ok = film_held(w, &["talk", "scene"], 1.2)
                    && !s.who.is_empty()
                    && s.who != "@player";
                if ok {
                    *FILM_FIRST_OTS.lock().unwrap() = Some((s.run, s.who.clone(), s.side));
                }
                ok
            },
            camera: film_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r32_05_the_other_one_answers",
            when: |w| {
                let Some(s) = film_shot(w) else {
                    return false;
                };
                let first = FILM_FIRST_OTS.lock().unwrap().clone();
                film_held(w, &["talk", "scene"], 1.2)
                    && !s.who.is_empty()
                    && s.who != "@player"
                    && first.is_some_and(|(_, who, _)| who != s.who)
            },
            camera: film_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r32_06_the_tavern_burns",
            when: |w| film_held(w, &["moment"], 1.6),
            camera: film_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r32_07_on_the_bell_road",
            when: |w| {
                film_held(w, &["establish"], 1.5)
                    && film_shot(w).is_some_and(|s| s.who == "halfbell")
            },
            camera: film_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r32_08_at_the_burnt_mill",
            when: |w| {
                w.get_resource::<engine_script::film::Filming>()
                    .is_some_and(|f| f.part >= 2)
                    && film_held(w, &["talk", "scene", "fight", "moment"], 1.2)
                    && live_player_at(w).is_some_and(|p| p.z < -78.0)
            },
            camera: film_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r32_09_the_shot_list",
            when: |w| {
                w.get_resource::<engine_script::film::Filming>()
                    .is_some_and(|f| f.ended || f.failure.is_some())
            },
            camera: film_pose,
            layout: story_layout,
        },
    ];
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "film panel"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(-20.0, 16.0, 46.0), DVec3::new(-38.0, 0.9, 28.0)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(10),
        Step::Shot("r32_00_the_film_begins"),
    ];
    for _ in 0..4200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The sweep's state for the shots: (the way playing, done, ways passed or flaky or failed).
pub(super) fn sweep_at(world: &World) -> (usize, bool, usize) {
    world
        .get_resource::<engine_script::sweep::Sweep>()
        .map_or((0, false, 0), |s| {
            let (p, f, x, _) = s.counts();
            (s.at, s.done, p + f + x)
        })
}

/// Between the sweep's shots the world runs half a second a frame, every fixed step of it (the
/// frame's cap would hold it to 8 steps, a quarter of that: a frame takes over 2 s at 1440p);
/// the director stops time for each shot.
pub(super) fn sweep_fast(world: &mut World) {
    let mut time = world.resource_mut::<Time>();
    time.set_source(TimeSource::Manual { step_secs: 0.5 });
    time.set_max_delta(0.5);
    world
        .resource_mut::<engine::core::prelude::FixedTime>()
        .set_max_steps(32);
}

/// The scene view's camera for the sweep's shots: through the director's camera while it
/// films the ways, else over the courtyard.
pub(super) fn sweep_pose(world: &mut World) -> (DVec3, DVec3) {
    film_shot(world).map_or(
        (DVec3::new(14.0, 18.0, 30.0), DVec3::new(2.0, 0.9, 0.0)),
        |s| (DVec3::from_array(s.from), DVec3::from_array(s.at)),
    )
}

/// The things A Rat in the Cellar's ways use in the tavern (the game has them in its tavern):
/// the coal store's door, the cheese barrel, the cellar's trap door and lantern, by the
/// miniature valley's cellar.
pub(super) fn rat_props(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let things = [
        (
            "Coal store door",
            Shape::Cuboid {
                size: [1.0, 1.9, 0.12],
            },
            MaterialPreset::WoodPlanks,
            DVec3::new(11.0, 0.95, -5.7),
        ),
        (
            "Cheese barrel",
            Shape::Cylinder {
                radius: 0.4,
                height: 0.9,
                segments: 16,
            },
            MaterialPreset::WoodPlanks,
            DVec3::new(8.6, 0.45, -3.2),
        ),
        (
            "Cellar trap door",
            Shape::Cuboid {
                size: [1.2, 0.06, 1.2],
            },
            MaterialPreset::WoodPlanks,
            DVec3::new(10.6, 0.03, -0.6),
        ),
        (
            "Cellar lantern",
            Shape::Cuboid {
                size: [0.22, 0.32, 0.22],
            },
            MaterialPreset::RustySteel,
            DVec3::new(10.2, 1.6, -1.4),
        ),
    ];
    for (name, shape, preset, at) in things {
        let mesh = MeshRenderer::new(shape, StandardMaterial::preset(preset));
        editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![
                (
                    "MeshRenderer",
                    serde_json::to_value(mesh).unwrap_or_default(),
                ),
                ("Interactable", json!({"verb": "Use", "reach_m": 2.5})),
            ],
            Transform::from_translation(at),
        );
    }
}

/// `editor --headless --size 2560x1440 --shots <dir> --script sweep`: the fewest ways of A Rat
/// in the Cellar that make every move (✂ Fewest ways; every way is the nightly test's) played
/// live, one after another (story.sweep, round 33, research §38), the story put back between
/// them, the film's director filming the ways (🎥 Film the ways); shots as the ways go by and
/// of the Story tab's 🔄 panel when they are all played. Run it from the repository's root.
pub fn sweep_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &FILM_PLACES);
            film_valley(world, editor);
            let lamp: Vec<Entity> = world
                .query::<(Entity, &Name)>()
                .iter(world)
                .filter(|(_, n)| n.as_str() == "Lamp post")
                .map(|(e, _)| e)
                .collect();
            for e in lamp {
                if let Some(mut t) = world.get_mut::<Transform>(e) {
                    t.translation = DVec3::new(6.4, 0.0, -5.2);
                }
            }
            rat_props(world, editor);
            crate::story::open(world, "quests/a_rat_in_the_cellar.quest");
        }
    };
    let go = |world: &mut World, _: &mut Editor| {
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        // As the film's: a June evening standing still, past the courier's hour.
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(0, 18.4)
        });
        // The player in the tavern's yard, where each way begins again.
        let player = engine_script::quest_world::player(world);
        if let Some(p) = player
            && let Some(mut t) = world.get_mut::<Transform>(p)
        {
            t.translation = DVec3::new(-2.0, 0.88, 9.0);
        }
        world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
            tab.film_watch = true;
            tab.sweep_speed = 8.0;
            tab.sweep_cover = true;
            tab.scroll_to = Some("sweep panel".into());
            if let Err(e) = call_api(world, "story.film", json!({"watch": true})) {
                engine::core::log::warn!("sweep shots: {e}");
            }
            if let Err(e) = call_api(
                world,
                "story.sweep",
                json!({"quest": "a_rat_in_the_cellar", "speed": 8, "cover": true}),
            ) {
                engine::core::log::warn!("sweep shots: {e}");
            }
        });
    };
    let moments = vec![
        LiveMoment {
            name: "r33_00_the_first_way",
            when: |w| {
                sweep_fast(w);
                film_held(w, &["talk", "scene"], 1.0) && sweep_at(w).0 == 0
            },
            camera: sweep_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r33_01_another_way",
            when: |w| {
                sweep_fast(w);
                sweep_at(w).0 >= 2 && film_held(w, &["establish"], 1.0)
            },
            camera: sweep_pose,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r33_02_halfway",
            when: |w| {
                sweep_fast(w);
                let (at, _, played) = sweep_at(w);
                played >= 4 && at >= 4 && film_held(w, &["talk", "scene", "establish"], 1.0)
            },
            camera: sweep_pose,
            layout: story_layout,
        },
        LiveMoment {
            name: "r33_03_every_way_played",
            when: |w| {
                sweep_fast(w);
                sweep_at(w).1
            },
            camera: sweep_pose,
            layout: story_layout,
        },
    ];
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "sweep panel"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(14.0, 18.0, 30.0), DVec3::new(2.0, 0.9, 0.0)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..6000 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// `editor --headless --size 2560x1440 --shots <dir> --script report`: bug reports that carry
/// a save (round 36, research §41). In the opening's tavern with the rat job going, a tester
/// files a report by hand; a live run sent along a way the quest doesn't have (straight from
/// the job to the rat killed) fails and files its own; its failed move is played again three
/// times from the story as it was when it began (how often it fails: its repro rate); then the
/// story moves on and the player walks off (a shot), and the tester's report puts both back.
pub fn report_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let dir_path = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir));
    let root = dir_path.join("scripts");
    let reports = dir_path.join("reports");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &OPENING_TAVERN);
            world.resource_mut::<EditorDock>().0 = scene_layout();
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        let _ = call_api(
            world,
            "story.report",
            json!({"dir": reports.to_string_lossy(), "auto": true}),
        );
        world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
            for l in ["wait 19", "startquest a_rat_in_the_cellar"] {
                tab.console_line = l.to_string();
                crate::story::run_console(world, &mut tab);
            }
            tab.scroll_to = Some("reports panel".into());
        });
    };
    let by_hand = |world: &mut World, _: &mut Editor| {
        if let Err(e) = call_api(
            world,
            "story.report",
            json!({"note": "Test report: the job offered at the counter", "by": "tester"}),
        ) {
            engine::core::log::warn!("report shots: {e}");
        }
    };
    let live = |world: &mut World, _: &mut Editor| {
        if let Err(e) = call_api(
            world,
            "story.live",
            json!({"quest": "a_rat_in_the_cellar", "moves": ["job ➡ killed"],
                   "restart": false, "speed": 1}),
        ) {
            engine::core::log::warn!("report shots: {e}");
        }
    };
    let wide = |_: &mut World| (DVec3::new(-2.2, 3.4, 9.4), DVec3::new(0.6, 0.7, 0.2));
    let moments = vec![
        LiveMoment {
            name: "r36_01_a_live_run_that_fails_files_its_own_report",
            when: |w| {
                let filed = w
                    .get_resource::<engine_script::live::LiveRun>()
                    .and_then(|r| r.filed.clone());
                filed.is_some_and(|id| open_report(w, &id))
            },
            camera: wide,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r36_02_its_failed_move_played_again_three_times",
            when: |w| {
                let (replaying, finished) = w
                    .get_resource::<engine_script::report::Reports>()
                    .map(|r| {
                        (
                            r.replay.is_some(),
                            r.finished.as_ref().map(|f| f.id.clone()),
                        )
                    })
                    .unwrap_or_default();
                if let Some(id) = finished {
                    return open_report(w, &id);
                }
                if !replaying {
                    let id = w
                        .get_resource::<engine_script::live::LiveRun>()
                        .and_then(|r| r.filed.clone());
                    if let Some(id) = id
                        && let Err(e) =
                            call_api(w, "story.report", json!({"replay": id, "times": 3}))
                    {
                        engine::core::log::warn!("report shots: {e}");
                    }
                }
                false
            },
            camera: wide,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r36_03_the_story_moved_on_and_the_player_walked_off",
            when: |w| {
                use std::sync::atomic::{AtomicU32, Ordering};
                static STEP: AtomicU32 = AtomicU32::new(0);
                match STEP.fetch_add(1, Ordering::Relaxed) {
                    0 => {
                        w.resource_scope(|w, mut tab: Mut<crate::story::StoryTab>| {
                            tab.console_line = "setstage a_rat_in_the_cellar cellar".into();
                            crate::story::run_console(w, &mut tab);
                            tab.report_open = None;
                        });
                        if let Some(p) = engine_script::quest_world::player(w)
                            && let Some(mut t) = w.get_mut::<Transform>(p)
                        {
                            t.translation = DVec3::new(2.4, 0.88, 3.2);
                        }
                        false
                    }
                    1..=20 => false,
                    _ => true,
                }
            },
            camera: wide,
            layout: scene_layout,
        },
        LiveMoment {
            name: "r36_04_the_testers_report_puts_both_back",
            when: |w| {
                use std::sync::atomic::{AtomicU32, Ordering};
                static STEP: AtomicU32 = AtomicU32::new(0);
                let tester = call_api(w, "story.report", json!({"list": true}))
                    .ok()
                    .and_then(|l| {
                        l["reports"].as_array().and_then(|a| {
                            a.iter()
                                .find(|r| r["by"] == "tester")
                                .and_then(|r| r["id"].as_str().map(String::from))
                        })
                    });
                let Some(id) = tester else {
                    return false;
                };
                match STEP.fetch_add(1, Ordering::Relaxed) {
                    0 => {
                        if let Err(e) =
                            call_api(w, "story.report", json!({"load": id, "game": false}))
                        {
                            engine::core::log::warn!("report shots: {e}");
                        }
                        false
                    }
                    1..=5 => false,
                    _ => open_report(w, &id),
                }
            },
            camera: wide,
            layout: scene_layout,
        },
    ];
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "reports panel"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(-2.2, 3.4, 9.4), DVec3::new(0.6, 0.7, 0.2)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(8),
        Step::Do(Box::new(by_hand)),
        Step::Wait(6),
        Step::Do(Box::new(live)),
    ];
    for _ in 0..1500 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// Opens report `id` in the Story tab's reports panel (the list read again): true once open.
/// Round 37's sample mods, only in the shots' copy of the story (not the game's): a kinder
/// innkeeper (her job node rewritten, a topic of her own), two rats (the same node again, and
/// the quest's title and the cellar's journal line), and an old copy of the game's node.
pub(super) const SAMPLE_KINDER: &str = r#"// SAMPLE MOD for the editor's shots, not the game's: the innkeeper's job, kinder.
title: RatJob
topic: Have you any work?
when: quest_stage("a_rat_in_the_cellar") == "job" and speaker_tag("innkeeper")
---
_: SAMPLE MOD. Work? Sit down first, you look half drowned. #line:5a000001
_: There's a rat in my cellar. My knees won't take the stairs. Three marks and supper. #line:5a000002
-> I'll do it. #line:41bb1328
    _: Bless you. The lantern's on the hook by the stairs. #line:5a000003
    <<set $rat_job_taken to true>>
===

title: RatRumour
topic: What's really in the cellar?
when: quest_stage("a_rat_in_the_cellar") == "job" and speaker_tag("innkeeper")
---
_: SAMPLE MOD. My husband swears it talks. He also swears he's sober. #line:5a000004
===
"#;

pub(super) const SAMPLE_TWO_RATS: &str = r#"// SAMPLE MOD for the editor's shots, not the game's: two rats.
title: RatJob
topic: Have you any work?
when: quest_stage("a_rat_in_the_cellar") == "job" and speaker_tag("innkeeper")
---
_: SAMPLE MOD. Two rats, not one. They've had the cheese and started on the ham. #line:5b000001
_: Two marks a rat and a bed for the night. #line:5b000002
-> I'll do it. #line:41bb1328
    _: The lantern's on the hook. Mind the barrels, and mind the second one. #line:5b000003
    <<set $rat_job_taken to true>>
===
"#;

pub(super) const SAMPLE_TWO_RATS_QUEST: &str = r#"{
  "title": "SAMPLE MOD: Two Rats in the Cellar",
  "stages": [
    { "id": "cellar", "log": "SAMPLE MOD. Two rats the size of cats, and the ham half gone. Two marks a rat." }
  ]
}"#;

/// The sample mods' load order: `on` names the ones switched on.
pub(super) fn sample_order(plugins: &Path, on: &[&str]) {
    let mut text = String::from("# Sample mods for the editor's shots (not the game's)\n");
    for m in [
        "sample_kinder_innkeeper",
        "sample_two_rats",
        "sample_old_copy",
    ] {
        if !on.contains(&m) {
            text.push_str("# ");
        }
        text.push_str(m);
        text.push_str(".json\n");
    }
    let _ = std::fs::write(plugins.join("load_order.txt"), text);
}

/// Round 37's shots: the innkeeper's job node in the Story tab as the game has it, then with a
/// sample mod on (its node and its new topic marked on the map), three mods and who wins, the
/// quest a mod changes, and the conversation in the game as the winning mod has it.
pub fn mods_shots(dir: String) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let dir_path = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir));
    let root = dir_path.join("scripts");
    let plugins = dir_path.join("plugins");
    let setup = {
        let root = root.clone();
        let plugins = plugins.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &OPENING_TAVERN);
            world.resource_mut::<EditorDock>().0 = graph_layout();
            let write = |rel: &str, text: &str| {
                let p = plugins.join(rel);
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(p, text);
            };
            for m in [
                "sample_kinder_innkeeper",
                "sample_two_rats",
                "sample_old_copy",
            ] {
                write(&format!("{m}.json"), "[]\n");
            }
            write(
                "sample_kinder_innkeeper/dialogue/shared/opening.yarn",
                SAMPLE_KINDER,
            );
            write(
                "sample_two_rats/dialogue/shared/opening.yarn",
                SAMPLE_TWO_RATS,
            );
            write(
                "sample_two_rats/quests/a_rat_in_the_cellar.quest",
                SAMPLE_TWO_RATS_QUEST,
            );
            // An old copy of the game's own node, as a mod made before the others would carry.
            let game = std::fs::read_to_string(root.join("dialogue/shared/opening.yarn"))
                .unwrap_or_default();
            let node: String = game
                .lines()
                .skip_while(|l| l.trim() != "title: RatJob")
                .scan(false, |done, l| {
                    if *done {
                        return None;
                    }
                    *done = l.trim() == "===";
                    Some(format!("{l}\n"))
                })
                .collect();
            write(
                "sample_old_copy/dialogue/shared/opening.yarn",
                &format!(
                    "// SAMPLE MOD for the editor's shots: an old copy of the game's node.\n{node}"
                ),
            );
            sample_order(&plugins, &[]);
            if let Err(e) = call_api(
                world,
                "story.mods",
                json!({"plugins": plugins.to_string_lossy()}),
            ) {
                engine::core::log::warn!("mods shots: {e}");
            }
            crate::story::open(world, "dialogue/shared/opening");
        }
    };
    let show = |path: &'static str, open: Option<&'static str>| {
        Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = graph_layout();
            {
                let mut tab = world.resource_mut::<crate::story::StoryTab>();
                tab.view = crate::story::StoryView::Map;
                tab.mod_open = open.map(str::to_string);
                tab.mods.1 = 0.0;
                tab.scroll_to = Some("mods panel".into());
            }
            if world.resource::<crate::story::StoryTab>().path != path {
                crate::story::open(world, path);
            }
            crate::story::reread(world);
        }))
    };
    // The card selected; `fit`: the whole file in view (a card a mod adds comes last), else
    // the card in the middle, near full size.
    let focus = |card: &'static str, fit: bool| {
        Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
            crate::story::focus(world, card);
            let mut tab = world.resource_mut::<crate::story::StoryTab>();
            if fit {
                tab.fit = true;
            } else {
                tab.zoom = 0.9;
            }
        }))
    };
    let order = |on: &'static [&'static str]| {
        let plugins = plugins.clone();
        Step::Do(Box::new(move |world: &mut World, _: &mut Editor| {
            sample_order(&plugins, on);
            let _ = call_api(world, "story.mods", json!({}));
        }))
    };
    let wide = (DVec3::new(-2.2, 3.4, 9.4), DVec3::new(0.6, 0.7, 0.2));
    let steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(wide.0, wide.1),
        Step::Wait(24),
        // As the game has it: the mods are in the load order, switched off.
        show("dialogue/shared/opening.yarn", None),
        Step::Wait(12),
        focus("RatJob", true),
        Step::Wait(8),
        Step::Shot("r37_01_the_innkeepers_job_as_the_game_has_it"),
        // One mod on: its node replaces the game's, its new topic joins hers.
        order(&["sample_kinder_innkeeper"]),
        show(
            "dialogue/shared/opening.yarn",
            Some("sample_kinder_innkeeper"),
        ),
        Step::Wait(12),
        focus("RatJob", true),
        Step::Wait(8),
        Step::Shot("r37_02_a_mod_rewrites_her_job_and_adds_a_topic"),
        // All three: two change her job (the last loaded wins), and an old copy of the game's
        // node, loaded last, quietly puts the game's back over both.
        order(&[
            "sample_kinder_innkeeper",
            "sample_two_rats",
            "sample_old_copy",
        ]),
        show("dialogue/shared/opening.yarn", Some("sample_old_copy")),
        Step::Wait(12),
        focus("RatJob", true),
        Step::Wait(8),
        Step::Shot("r37_03_three_mods_and_an_old_copy_undoes_both"),
        // The old copy off: the two rats win; the quest they change.
        order(&["sample_kinder_innkeeper", "sample_two_rats"]),
        show("quests/a_rat_in_the_cellar.quest", Some("sample_two_rats")),
        Step::Wait(12),
        focus("cellar", false),
        Step::Wait(8),
        Step::Shot("r37_04_the_quest_as_the_two_rats_mod_changes_it"),
        // In the game: the innkeeper says the winning mod's words.
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world.resource_mut::<EditorDock>().0 = scene_layout();
            crate::story::open(world, "dialogue/shared/opening");
        })),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            let sky = world
                .resource::<TypeRegistry>()
                .resource("Sky")
                .map(|r| r.patch);
            if let Some(patch) = sky {
                let _ = patch(
                    world,
                    json!({"hour": 18.4, "day_of_year": 165.0, "hours_per_second": 0.0}),
                );
            }
            world.resource_scope(|world, mut tab: Mut<crate::story::StoryTab>| {
                for l in ["wait 19", "startquest a_rat_in_the_cellar"] {
                    tab.console_line = l.to_string();
                    crate::story::run_console(world, &mut tab);
                }
            });
        })),
        Step::Camera(wide.0, wide.1),
        Step::Wait(30),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            if let Err(e) = call_api(
                world,
                "story.start",
                json!({"path": "dialogue/shared/opening", "node": "RatJob",
                       "owner": "Innkeeper"}),
            ) {
                engine::core::log::warn!("mods shots: {e}");
            }
            let mut tab = world.resource_mut::<crate::story::StoryTab>();
            tab.mod_open = None;
            tab.mods.1 = 0.0;
            tab.scroll_to = Some("conversation".into());
        })),
        Step::Wait(14),
        Step::Do(Box::new(|world: &mut World, _: &mut Editor| {
            world
                .resource_mut::<Time>()
                .set_source(TimeSource::Manual { step_secs: 0.0 });
        })),
        Step::Camera(wide.0, wide.1),
        Step::Wait(4),
        Step::Shot("r37_05_in_the_game_she_says_the_winning_mods_words"),
    ];
    ShotScript::new(dir, steps)
}

pub(super) fn open_report(world: &mut World, id: &str) -> bool {
    let Ok(rep) = call_api(world, "story.report", json!({"read": id})) else {
        return false;
    };
    let mut tab = world.resource_mut::<crate::story::StoryTab>();
    tab.report_open = Some((id.to_string(), rep));
    tab.reports.1 = 0.0;
    tab.scroll_to = Some("reports panel".into());
    true
}

/// The quest map shots' layout: the Story tab alone.
pub(super) fn graph_layout() -> DockState<Tab> {
    DockState::new(vec![Tab::Story, Tab::Scripts])
}

/// The scene shots' layout: the Story tab left, the game right at full height.
pub(super) fn scene_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Story, Tab::Scripts]);
    let surface = dock.main_surface_mut();
    let [_story, _view] = surface.split_right(NodeIndex::root(), 0.5, vec![Tab::Viewport]);
    dock
}

/// The story shots' layout: the Story tab left at full height, the game over Details right.
pub(super) fn story_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Story, Tab::Scripts]);
    let surface = dock.main_surface_mut();
    let [_story, right] = surface.split_right(NodeIndex::root(), 0.64, vec![Tab::Viewport]);
    let [_view, _details] = surface.split_below(right, 0.6, vec![Tab::Inspector]);
    dock
}

/// The Scripts tab wide with the Story tab beside it.
pub(super) fn story_text_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Scripts]);
    let surface = dock.main_surface_mut();
    let [_scripts, _story] = surface.split_right(NodeIndex::root(), 0.52, vec![Tab::Story]);
    dock
}

/// The Sequencer shots' layout: the scene view over the Sequencer (the Curves tab behind it).
pub(super) fn sequencer_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Viewport]);
    let surface = dock.main_surface_mut();
    let [_view, _seq] =
        surface.split_below(NodeIndex::root(), 0.5, vec![Tab::Sequencer, Tab::Curves]);
    dock
}

/// The Curves shots' layout: the scene view over the Curves tab, full width.
pub(super) fn curves_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Viewport]);
    let surface = dock.main_surface_mut();
    let [_view, _curves] = surface.split_below(NodeIndex::root(), 0.46, vec![Tab::Curves]);
    dock
}

/// The evening sky, held (Play starts the sky from the scene's time).
pub(super) fn dusk_sky(world: &mut World) {
    let sky = world
        .resource::<TypeRegistry>()
        .resource("Sky")
        .map(|r| r.patch);
    if let Some(patch) = sky {
        let _ = patch(world, json!({"hour": 19.6, "hours_per_second": 0.0}));
    }
}

/// The tests shots' layout: the Scripts tab wide, the game beside it, Details under that.
pub(super) fn tests_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Scripts]);
    let surface = dock.main_surface_mut();
    let [_scripts, right] = surface.split_right(NodeIndex::root(), 0.62, vec![Tab::Viewport]);
    let [_view, _details] = surface.split_below(right, 0.62, vec![Tab::Inspector]);
    dock
}

/// The props shots' layout: the viewport, and the Details panel beside it at full height.
pub(super) fn props_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Viewport, Tab::Scripts]);
    let surface = dock.main_surface_mut();
    let [_view, _details] = surface.split_right(NodeIndex::root(), 0.64, vec![Tab::Inspector]);
    dock
}

/// The debugging shots' layout: the Scripts tab wider, for the stop's panel beside the code.
pub(super) fn debug_layout() -> DockState<Tab> {
    let mut dock = DockState::new(vec![Tab::Scripts]);
    let surface = dock.main_surface_mut();
    let [_scripts, right] = surface.split_right(NodeIndex::root(), 0.7, vec![Tab::Viewport]);
    let [_view, _details] = surface.split_below(right, 0.6, vec![Tab::Inspector]);
    dock
}

pub(super) fn copy_dir(from: &Path, to: &Path) {
    let _ = std::fs::create_dir_all(to);
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let target = to.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target);
        } else {
            let _ = std::fs::copy(&path, &target);
        }
    }
}

// ------------------------------------------------- round 48: what the town thinks of you

/// The standing shots' state: when the last talk began and the quest was done (seconds).
#[derive(Resource, Default)]
pub(super) struct StandingShot {
    pub(super) talked: Option<f64>,
    pub(super) quest: Option<f64>,
}

/// What the RPG was asked to pay (SHOT-ONLY: the editor has no RPG).
#[derive(Resource, Default)]
pub(super) struct StandingPaid(Vec<String>);

/// What each of the market's people thinks of the player, as the RPG's reputation would write
/// it (SHOT-ONLY: the editor has no RPG): Maud saw them lift something at her door, Watchman
/// Aldo was told of it, and Ilse has had their custom and their help.
pub(super) fn standing_regard(world: &mut World) {
    use engine::world::{Regard, RegardTier};
    let Some(me) = engine_script::quest_world::player(world) else {
        return;
    };
    for (name, tier, value) in [
        ("Maud", RegardTier::Distrusted, -24),
        ("Watchman Aldo", RegardTier::Distrusted, -31),
        ("Ilse", RegardTier::Honoured, 70),
    ] {
        if let Some(e) = named_entity(world, name) {
            world.entity_mut(e).insert(Regard {
                of: me,
                value,
                tier,
                fears: false,
            });
        }
    }
}

/// `editor --headless --size 2560x1440 --shots <dir> --script standing`: round 48, what the
/// town thinks of the player, in the law shots' market yard by day. Maud, who distrusts them,
/// greets them coldly; Ilse, who honours them, warmly; the watchman who distrusts them warns
/// them; a quest finished pays its rewards (the Quests panel); and one of the Tangle is known to
/// the fence at once. `standing_before`: the same people and the same talks as the story played
/// them before this round (run with that build).
pub fn standing_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            fence_wagon(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 10.0;
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": hour, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        standing_stand_in_rpg(world);
        standing_regard(world);
        // One of the Tangle, its first rank (SHOT-ONLY: as the RPG's `rank_thieves_guild`).
        let _ = call_api(
            world,
            "story.facts",
            json!({"set": {"rank_thieves_guild": 1}}),
        );
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.resource_mut::<crate::story::StoryTab>().scroll_to = Some("conversation".into());
    };
    let director = std::sync::Arc::new(live_director_at(
        dir.clone(),
        standing_moments(before),
        "conversation",
    ));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(1.0, 2.4, 5.5), LAW_STALL + DVec3::Y * 0.8),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..2400 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            // The quest's card in view while its moment lasts.
            if w.get_resource::<StandingShot>()
                .is_some_and(|s| s.quest.is_some())
            {
                w.resource_mut::<crate::story::StoryTab>().scroll_to =
                    Some("play valley_dawn".into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The RPG's purse and reputation, stood in for the shot (SHOT-ONLY): experience granted, a
/// deed known, standing given, a guild joined, each noted and paid.
pub(super) fn standing_stand_in_rpg(world: &mut World) {
    world.insert_resource(StandingPaid::default());
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    for api in [
        "rpg.grant_xp",
        "rpg.deed",
        "rpg.standing",
        "rpg.join",
        "rpg.give",
    ] {
        apis.register(api, "SHOT-ONLY stand-in", "{}", move |w, args| {
            w.resource_mut::<StandingPaid>()
                .0
                .push(format!("{api} {args}"));
            Ok(json!({"ok": true}))
        });
    }
}

/// Puts the player before `who`, a step and a half off on the yard's side, and opens the
/// shared talk with them (the Story tab on talk.yarn: its conversation is the one shown).
pub(super) fn standing_talk(world: &mut World, who: &str) -> bool {
    let Some(e) = named_entity(world, who) else {
        return false;
    };
    let Some(at) = world.get::<Transform>(e).map(|t| t.translation) else {
        return false;
    };
    let toward_yard = DVec3::new(2.0 - at.x, 0.0, 4.0 - at.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let me = DVec3::new(at.x, 0.6, at.z) + toward_yard * 1.4;
    fence_put_player(world, me, at);
    fence_talk(world, who, "dialogue/shared/talk.yarn");
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    true
}

/// The talk has said its greeting (or waited long enough).
pub(super) fn standing_greeted(world: &mut World) -> bool {
    let now = law_now(world);
    let at = world.resource::<StandingShot>().talked.unwrap_or(now);
    ((law_options(world) || !fence_said(world).is_empty()) && now - at > 2.5) || now - at > 25.0
}

/// The player and whoever they are talking to, side on.
pub(super) fn standing_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let who = call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["current"]["owner"].as_str().map(str::to_string))
        .unwrap_or_default();
    let q = named_entity(world, &who)
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(LAW_STALL);
    let (from, at) = side_on(p, q, LAW_SHRINE);
    (from + DVec3::Y * 0.3, at)
}

/// The yard from across it, the stall and the wagon.
pub(super) fn standing_yard_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(9.0, 4.0, 11.0), DVec3::new(2.5, 0.6, 1.0))
}

/// The standing shots' moments (round 48).
pub(super) fn standing_moments(before: bool) -> Vec<LiveMoment> {
    let shot = |after: &'static str, b: &'static str| if before { b } else { after };
    vec![
        // Maud: she distrusts them.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && standing_talk(w, "Maud"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r48_00_distrusted", "r48b_00_distrusted"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        // Ilse at her stall: she honours them.
        LiveMoment {
            name: "",
            when: |w| standing_talk(w, "Ilse"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r48_01_honoured", "r48b_01_honoured"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        // The watchman: he has heard, and has his eye on them.
        LiveMoment {
            name: "",
            when: |w| standing_talk(w, "Watchman Aldo"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r48_02_the_watch", "r48b_02_the_watch"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        // A quest done: what it pays (the Quests panel).
        LiveMoment {
            name: "",
            when: |w| {
                let _ = call_api(w, "story.stop", json!({}));
                // Done by hand (its wolves stay out of the market).
                let _ = call_api(w, "story.quests", json!({"complete": "valley_dawn"}));
                crate::story::open(w, "quests/valley_dawn.quest");
                let now = law_now(w);
                w.resource_mut::<StandingShot>().quest = Some(now);
                true
            },
            camera: standing_yard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r48_03_quest_paid", "r48b_03_quest_paid"),
            when: |w| {
                let now = law_now(w);
                let at = w.resource::<StandingShot>().quest.unwrap_or(now);
                let paid = w
                    .get_resource::<engine_script::story::QuestBook>()
                    .and_then(|b| b.runs.get("valley_dawn"))
                    .is_some_and(|r| r.state == engine_script::story::QuestState::Completed);
                (paid && now - at > 3.0) || now - at > 12.0
            },
            camera: standing_yard_view,
            layout: story_layout,
        },
        // Imke: one of the Tangle is known to her at once.
        LiveMoment {
            name: "",
            when: |w| {
                w.resource_mut::<StandingShot>().quest = None;
                let _ = call_api(w, "story.stop", json!({}));
                fence_put_player(w, FENCE_STOP, FENCE_SPOT);
                let _ = call_api(
                    w,
                    "story.start",
                    json!({"path": "dialogue/shared/fence.yarn", "node": "FenceAsk",
                           "owner": FENCE_NAME}),
                );
                crate::story::open(w, "dialogue/shared/fence.yarn");
                let now = law_now(w);
                w.resource_mut::<StandingShot>().talked = Some(now);
                true
            },
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r48_04_the_tangle", "r48b_04_the_tangle"),
            when: |w| {
                let now = law_now(w);
                let at = w.resource::<StandingShot>().talked.unwrap_or(now);
                (law_options(w) && now - at > 2.0) || now - at > 20.0
            },
            camera: fence_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------ round 49: robbed on the road

/// Wat, who put the player down and robbed them on the river road, idling at the market yard's
/// far corner; Cutpurse Nell, who robbed them later, far off across the Valley (out of the
/// watch's reach).
pub(super) const ROBBER: &str = "Wat";
pub(super) const ROBBER_AT: DVec3 = DVec3::new(-4.0, 0.0, 9.5);
pub(super) const CUTPURSE: &str = "Cutpurse Nell";
pub(super) const CUTPURSE_AT: DVec3 = DVec3::new(900.0, 0.0, 0.0);

/// The robbed shots' state: when the last step was taken and when the line waited for was
/// first heard (seconds), and the Story tab's side to keep in view (else the conversation).
#[derive(Resource, Default)]
pub(super) struct RobbedShot {
    pub(super) at: Option<f64>,
    pub(super) heard: Option<f64>,
    pub(super) panel: Option<&'static str>,
    /// Wat taken: the shot walks him in at the lockup's door once he is at it (how far along
    /// [`LAW_WAY_IN`] he is).
    pub(super) walk_in: bool,
    pub(super) way_in: usize,
}

/// What each one carries, as the RPG's belongings would hold it (SHOT-ONLY: the editor has no
/// RPG), by entity bits; 0 is the player.
#[derive(Resource, Default)]
pub(super) struct RobbedPockets {
    pub(super) me: u64,
    pub(super) all: HashMap<u64, Value>,
}

/// `editor --headless --size 2560x1440 --shots <dir> --script robbed`: round 49, robbed on the
/// road, in the law shots' market yard by day. Wat put the player down on the river road and
/// took their purse and the pitchfork (told as the RPG tells it: the editor has no RPG); a
/// quest starts to get it back. Wat, idling at the yard's corner, knows them ("That's twice
/// I've put you on your back") and won't give it back; the player tells the watchman, who goes
/// for Wat, takes him (his words over his head), turns out his pockets and walks him to the
/// lockup; the player collects their things from the watch. Then Cutpurse Nell robs them far
/// off, out of the watch's reach: the hue is raised, and three days on the Valley answers for
/// the robbery. Then the law panel. `robbed_before`: the same robbery and talks as the story
/// played them before this round (run with that build).
pub fn robbed_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            robbed_robbers(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 10.0;
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": hour, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        robbed_stand_in_rpg(world);
        // Wat has put them down twice (SHOT-ONLY: as the RPG's `beaten_by_<name>` count).
        let _ = call_api(world, "story.facts", json!({"set": {"beaten_by_wat": 2}}));
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(RobbedShot::default());
    };
    let director = std::sync::Arc::new(live_director_at(
        dir.clone(),
        robbed_moments(before),
        "conversation",
    ));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(1.0, 2.4, 5.5), LAW_STALL + DVec3::Y * 0.8),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..3000 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            // The quest's card or the law panel in view while their moments last.
            if let Some(p) = w.get_resource::<RobbedShot>().and_then(|s| s.panel) {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            robbed_walk_in(w);
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The lockup's doorway is too narrow for NPC AI's walkers (the escort shots walk the player
/// in by hand too): once Wat, taken, is at it, the shot takes him off his errand and walks him
/// in to the cot, and says he arrived there as NPC AI would (SHOT-ONLY).
pub(super) fn robbed_walk_in(world: &mut World) {
    let Some((true, k)) = world
        .get_resource::<RobbedShot>()
        .map(|s| (s.walk_in, s.way_in))
    else {
        return;
    };
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.delta_secs_f64());
    let Some(e) = named_entity(world, ROBBER) else {
        return;
    };
    let Some(p) = world.get::<Transform>(e).map(|t| t.translation) else {
        return;
    };
    let flat = |a: DVec3, b: DVec3| DVec3::new(b.x - a.x, 0.0, b.z - a.z);
    if k == 0 {
        if flat(p, LAW_WAY_IN[1]).length() < 2.0 {
            world.resource_mut::<RobbedShot>().way_in = 1;
            let _ = call_api(
                world,
                "npc.errand",
                json!({"who": e.to_bits(), "off": true}),
            );
        }
        return;
    }
    let Some(goal) = LAW_WAY_IN.get(k).copied() else {
        world.resource_mut::<RobbedShot>().walk_in = false;
        world.write_message(engine::world::StoryEvent {
            kind: "arrive".into(),
            actor: Some(e),
            item: "law.robber_cell".into(),
            place: "village.lockup.cell".into(),
            ..Default::default()
        });
        return;
    };
    let d = flat(p, goal);
    if d.length() < 0.05 {
        world.resource_mut::<RobbedShot>().way_in = k + 1;
        return;
    }
    let step = (1.1 * dt).min(d.length());
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.translation += d.normalize() * step;
        t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
    }
}

/// Wat at the yard's far corner (a stand-in body, someone to talk to; NPC AI walks him once
/// the watch takes him), and Cutpurse Nell far off (no body: she is never seen).
pub(super) fn robbed_robbers(world: &mut World, editor: &mut Editor) {
    let wat = editor::spawn_with(
        world,
        editor,
        ROBBER.into(),
        vec![(
            "Talk",
            json!({"path": "", "node": "", "tags": ["drifter"], "verb": "Talk"}),
        )],
        Transform::from_translation(ROBBER_AT).with_rotation(Quat::from_rotation_y(-2.4)),
    );
    world.spawn((
        Name::new(format!("{ROBBER} (stand-in body)")),
        Transform::from_xyz(0.0, 0.6, 0.0),
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(0x7a5a3a),
        ),
        ChildOf(wat),
    ));
    editor::spawn_with(
        world,
        editor,
        CUTPURSE.into(),
        vec![],
        Transform::from_translation(CUTPURSE_AT),
    );
}

/// Whose pockets `args` asks after: its `who` (the player's bits, or none, are the player's).
pub(super) fn robbed_key(world: &World, args: &Value) -> u64 {
    let me = world.resource::<RobbedPockets>().me;
    match args["who"].as_u64() {
        Some(w) if w != me => w,
        _ => 0,
    }
}

/// The RPG's belongings and purse, stood in for the shot (SHOT-ONLY): what each one carries
/// (`rpg.describe`), chits paid out of a purse (`rpg.pay`), chits and things given
/// (`rpg.give`), and what is marked someone's taken off another (`rpg.confiscate`). The player
/// has 100 chits till they are robbed; Wat has their 40 and his own 6, their pitchfork and his
/// knife.
pub(super) fn robbed_stand_in_rpg(world: &mut World) {
    let me = engine_script::quest_world::player(world).map_or(0, Entity::to_bits);
    let wat = named_entity(world, ROBBER).map_or(1, Entity::to_bits);
    let nell = named_entity(world, CUTPURSE).map_or(2, Entity::to_bits);
    let mut all = HashMap::new();
    all.insert(0, json!({"chits": 100, "stacks": []}));
    all.insert(
        wat,
        json!({"chits": 46, "stacks": [
            {"item": "pitchfork", "name": "Pitchfork", "count": 1, "value_chits": 30,
             "stolen_from": "Player"},
            {"item": "knife", "name": "Knife", "count": 1, "value_chits": 8, "stolen_from": null}
        ]}),
    );
    all.insert(nell, json!({"chits": 0, "stacks": []}));
    world.insert_resource(RobbedPockets { me, all });
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register(
        "rpg.describe",
        "SHOT-ONLY stand-in: {who} -> {belongings: {chits, stacks}}",
        "{}",
        |w, args| {
            let k = robbed_key(w, &args);
            let b = w.resource::<RobbedPockets>().all.get(&k).cloned();
            Ok(json!({"belongings": b.unwrap_or(json!({"chits": 0, "stacks": []}))}))
        },
    );
    apis.register(
        "rpg.pay",
        "SHOT-ONLY stand-in: {who, amount}",
        "{}",
        |w, args| {
            let k = robbed_key(w, &args);
            let mut p = w.resource_mut::<RobbedPockets>();
            let b = p.all.entry(k).or_insert(json!({"chits": 0, "stacks": []}));
            let have = b["chits"].as_u64().unwrap_or(0);
            let want = args["amount"].as_u64().unwrap_or(0);
            if want > have {
                return Ok(json!({"ok": false, "why": "You haven't the chits."}));
            }
            b["chits"] = json!(have - want);
            Ok(json!({"ok": true}))
        },
    );
    apis.register(
        "rpg.give",
        "SHOT-ONLY stand-in: {who, item, count}",
        "{}",
        |w, args| {
            let k = robbed_key(w, &args);
            let mut p = w.resource_mut::<RobbedPockets>();
            let b = p.all.entry(k).or_insert(json!({"chits": 0, "stacks": []}));
            let n = args["count"].as_u64().unwrap_or(1);
            if args["item"] == "chit" {
                b["chits"] = json!(b["chits"].as_u64().unwrap_or(0) + n);
            } else if let Some(s) = b["stacks"].as_array_mut() {
                s.push(
                    json!({"item": args["item"], "name": args["item"], "count": n,
                              "value_chits": 0, "stolen_from": null}),
                );
            }
            Ok(json!({"ok": true}))
        },
    );
    apis.register(
        "rpg.confiscate",
        "SHOT-ONLY stand-in: {who, owner} -> {taken}",
        "{}",
        |w, args| {
            let k = robbed_key(w, &args);
            let owner = args["owner"].clone();
            let mut p = w.resource_mut::<RobbedPockets>();
            let b = p.all.entry(k).or_insert(json!({"chits": 0, "stacks": []}));
            let (taken, kept): (Vec<Value>, Vec<Value>) = b["stacks"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .partition(|s| s["stolen_from"] == owner);
            b["stacks"] = json!(kept);
            Ok(json!({"ok": true, "taken": taken}))
        },
    );
}

/// The RPG's word that `robber` put the player down and robbed them on the river road, taking
/// `chits` and `item` (SHOT-ONLY: the editor has no RPG): its `defeated` and `robbed` story
/// events, the goods moved to the robber's pockets marked the player's.
pub(super) fn robbed_rob(
    world: &mut World,
    robber: &str,
    item: (&str, &str, u64),
    chits: u64,
) -> bool {
    let (Some(r), Some(me)) = (
        named_entity(world, robber),
        engine_script::quest_world::player(world),
    ) else {
        return false;
    };
    {
        let mut p = world.resource_mut::<RobbedPockets>();
        if let Some(b) = p.all.get_mut(&0) {
            b["chits"] = json!(b["chits"].as_u64().unwrap_or(0).saturating_sub(chits));
        }
        let b = p
            .all
            .entry(r.to_bits())
            .or_insert(json!({"chits": 0, "stacks": []}));
        let (id, name, worth) = item;
        if !b["stacks"]
            .as_array()
            .is_some_and(|s| s.iter().any(|s| s["item"] == id))
        {
            b["chits"] = json!(b["chits"].as_u64().unwrap_or(0) + chits);
            if let Some(s) = b["stacks"].as_array_mut() {
                s.push(
                    json!({"item": id, "name": name, "count": 1, "value_chits": worth,
                              "stolen_from": "Player"}),
                );
            }
        }
    }
    for (kind, what, amount) in [
        ("defeated", "outcome.robbed".to_string(), 0.0),
        ("robbed", format!("item.{}", item.0), chits as f64),
    ] {
        world.write_message(engine::world::StoryEvent {
            kind: kind.into(),
            actor: Some(r),
            target: Some(me),
            item: what,
            place: "river_road".into(),
            amount,
        });
    }
    robbed_mark(world);
    true
}

/// Marks the time of the step just taken (and forgets the line last waited for).
pub(super) fn robbed_mark(world: &mut World) -> bool {
    let now = law_now(world);
    let mut s = world.resource_mut::<RobbedShot>();
    s.at = Some(now);
    s.heard = None;
    true
}

/// Seconds since the last step.
pub(super) fn robbed_since(world: &World) -> f64 {
    let now = law_now(world);
    now - world
        .get_resource::<RobbedShot>()
        .and_then(|s| s.at)
        .unwrap_or(now)
}

pub(super) fn robbed_panel(world: &mut World, panel: Option<&'static str>) {
    world.resource_mut::<RobbedShot>().panel = panel;
}

/// Whether any conversation or scene so far said a line with `needle` in it.
pub(super) fn robbed_said(world: &mut World, needle: &str) -> bool {
    call_api(world, "story.state", json!({})).is_ok_and(|s| {
        s["all"].as_array().into_iter().flatten().any(|r| {
            r["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|l| l["text"].as_str().is_some_and(|t| t.contains(needle)))
        })
    })
}

/// `min` seconds after a line with `needle` in it was first said, or `max` seconds after the
/// last step.
pub(super) fn robbed_heard_for(world: &mut World, needle: &str, min: f64, max: f64) -> bool {
    let now = law_now(world);
    if world.resource::<RobbedShot>().heard.is_none() && robbed_said(world, needle) {
        world.resource_mut::<RobbedShot>().heard = Some(now);
    }
    let done = robbed_since(world) > max
        || world
            .resource::<RobbedShot>()
            .heard
            .is_some_and(|h| now - h > min);
    if done {
        world.resource_mut::<RobbedShot>().heard = None;
    }
    done
}

/// Talks to `who` (the shared talk), the Story tab on `file` and its conversation.
pub(super) fn robbed_talk(world: &mut World, who: &str, file: &str) -> bool {
    if robbed_since(world) < 2.0 || !standing_talk(world, who) {
        return false;
    }
    crate::story::open(world, file);
    robbed_panel(world, None);
    robbed_mark(world)
}

/// Picks the option starting `start` once the conversation shows its options, and brings the
/// card it goes to (`card`, if any) to the middle of the Story tab's map.
pub(super) fn robbed_choose(world: &mut World, start: &str, card: &str) -> bool {
    if !choose_option(world, start) {
        return false;
    }
    if !card.is_empty() {
        crate::story::focus(world, card);
    }
    robbed_mark(world)
}

pub(super) fn robbed_at(world: &mut World, name: &str, or: DVec3) -> DVec3 {
    named_entity(world, name)
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(or)
}

/// The player and the watchman side on, from higher and further off than the law shots' view,
/// over the villagers who gather round.
pub(super) fn robbed_guard_view(world: &mut World) -> (DVec3, DVec3) {
    let (from, at) = law_guard_view(world);
    let out = DVec3::new(from.x - at.x, 0.0, from.z - at.z);
    (from + out * 0.35 + DVec3::Y * 1.6, at - DVec3::Y * 0.2)
}

/// The yard from its open side: the stall, the player, and Wat at the far corner.
pub(super) fn robbed_yard_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(9.0, 4.2, 13.5), DVec3::new(-1.0, 0.6, 5.0))
}

/// The watchman and Wat side on, as he takes him.
pub(super) fn robbed_pair_view(world: &mut World) -> (DVec3, DVec3) {
    let g = law_guard_at(world).unwrap_or(LAW_POST);
    let r = robbed_at(world, ROBBER, ROBBER_AT);
    let (from, at) = side_on(g, r, LAW_STALL);
    (from + DVec3::Y * 0.3, at)
}

/// Behind Wat and to his side as he is walked to the lockup, looking on toward it.
pub(super) fn robbed_walk_view(world: &mut World) -> (DVec3, DVec3) {
    let r = robbed_at(world, ROBBER, ROBBER_AT);
    let ahead = DVec3::new(LAW_CELL.x - r.x, 0.0, LAW_CELL.z - r.z)
        .try_normalize()
        .unwrap_or(DVec3::NEG_Z);
    let side = DVec3::new(-ahead.z, 0.0, ahead.x);
    (
        DVec3::new(r.x, 0.0, r.z) - ahead * 5.0 + side * 3.0 + DVec3::Y * 3.4,
        DVec3::new(r.x, 0.0, r.z) + ahead * 2.0 + DVec3::Y * 0.5,
    )
}

/// The robbed shots' moments (round 49).
pub(super) fn robbed_moments(before: bool) -> Vec<LiveMoment> {
    let shot = |after: &'static str, b: &'static str| if before { b } else { after };
    let mut moments = vec![
        // The RPG's word: Wat put the player down on the river road and robbed them.
        LiveMoment {
            name: "",
            when: |w| {
                if law_clock(w) < 3.0 || !robbed_rob(w, ROBBER, ("pitchfork", "Pitchfork", 30), 40)
                {
                    return false;
                }
                crate::story::open(w, "quests/robbed_on_the_road.quest");
                robbed_panel(w, Some("play robbed_on_the_road"));
                true
            },
            camera: robbed_yard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r49_00_robbed", "r49b_00_robbed"),
            when: |w| robbed_since(w) > 4.0,
            camera: robbed_yard_view,
            layout: story_layout,
        },
        // Wat at the yard's corner: he knows them.
        LiveMoment {
            name: "",
            when: |w| robbed_talk(w, ROBBER, "dialogue/shared/robbed.yarn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r49_01_you_again", "r49b_01_you_again"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
    ];
    if !before {
        moments.extend([
            // "Give back what you took."
            LiveMoment {
                name: "",
                when: |w| robbed_choose(w, "Give back what you took.", "GiveItBack"),
                camera: standing_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "r49_02_give_it_back",
                when: |w| {
                    (law_options(w) && robbed_heard_for(w, "Finders keepers", 1.0, 15.0))
                        || robbed_since(w) > 15.0
                },
                camera: standing_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "",
                when: |w| robbed_choose(w, "Never mind.", ""),
                camera: standing_view,
                layout: story_layout,
            },
        ]);
    }
    // The watchman at his post.
    moments.extend([
        LiveMoment {
            name: "",
            when: |w| robbed_talk(w, "Watchman Aldo", "dialogue/shared/law.yarn"),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r49_03_the_watch", "r49b_03_the_watch"),
            when: |w| {
                let greeted = standing_greeted(w);
                if greeted {
                    crate::story::focus(w, "Robbed");
                }
                greeted
            },
            camera: robbed_guard_view,
            layout: story_layout,
        },
    ]);
    if before {
        return moments;
    }
    moments.extend([
        // "I've been robbed." "By whom?" "Wat. They took my purse (40 chits) and the
        // pitchfork." He's near: the watchman goes for him.
        LiveMoment {
            name: "",
            when: |w| robbed_choose(w, "I've been robbed.", "Robbed"),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| robbed_choose(w, "Wat.", ""),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r49_04_wait_here",
            when: |w| robbed_heard_for(w, "Wait here.", 1.2, 15.0),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        // He reaches Wat and takes him, his words over his head.
        LiveMoment {
            name: "",
            when: |w| {
                robbed_panel(w, Some("law"));
                robbed_mark(w)
            },
            camera: robbed_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r49_05_taken",
            when: |w| robbed_heard_for(w, "In the Seal's name", 1.0, 75.0),
            camera: robbed_pair_view,
            layout: story_layout,
        },
        // Wat walked to the lockup, the watchman behind (the cell's door open for him:
        // SHOT-ONLY, as the escort shots' stand-in door).
        LiveMoment {
            name: "",
            when: |w| {
                if let Some(mut t) =
                    crate::shots::find(w, LAW_DOOR).and_then(|e| w.get_mut::<Transform>(e))
                {
                    t.rotation = Quat::from_rotation_y(-1.55);
                }
                w.resource_mut::<RobbedShot>().walk_in = true;
                robbed_mark(w)
            },
            camera: robbed_walk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r49_06_to_the_lockup",
            when: |w| robbed_since(w) > 5.0,
            camera: robbed_walk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: robbed_mark,
            camera: law_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r49_07_held",
            when: |w| {
                let held = call_api(w, "story.law", json!({}))
                    .is_ok_and(|l| l["fetching"].is_null() && l["robbed"].is_array());
                (held && robbed_since(w) > 1.5) || robbed_since(w) > 100.0
            },
            camera: law_cell_view,
            layout: story_layout,
        },
        // Back to the watchman: "Did you get my things back?"
        LiveMoment {
            name: "",
            when: |w| robbed_talk(w, "Watchman Aldo", "dialogue/shared/law.yarn"),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| robbed_choose(w, "Did you get my things back?", "Collect"),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r49_08_collected",
            when: |w| robbed_heard_for(w, "Count them.", 1.5, 15.0),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        // Cutpurse Nell robs them far off: told to the watch, the hue is raised.
        LiveMoment {
            name: "",
            when: |w| {
                robbed_since(w) > 3.0
                    && robbed_rob(w, CUTPURSE, ("good_boots", "Good boots", 25), 20)
            },
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| robbed_talk(w, "Watchman Aldo", "dialogue/shared/law.yarn"),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| robbed_choose(w, "I've been robbed.", "Robbed"),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| robbed_choose(w, "Cutpurse Nell.", ""),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r49_09_hue_raised",
            when: |w| robbed_heard_for(w, "That's the law.", 1.5, 20.0),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        // Three days on, Nell not taken: the Valley answers for the robbery.
        LiveMoment {
            name: "",
            when: |w| {
                if robbed_since(w) < 2.0 {
                    return false;
                }
                let _ = call_api(w, "story.stop", json!({}));
                engine_script::quest_world::wait_hours(w, 73.0);
                robbed_mark(w)
            },
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| robbed_talk(w, "Watchman Aldo", "dialogue/shared/law.yarn"),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| robbed_choose(w, "The one who robbed me was never taken.", "Answers"),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r49_10_the_valley_answers",
            when: |w| robbed_heard_for(w, "for what was taken.", 1.5, 20.0),
            camera: robbed_guard_view,
            layout: story_layout,
        },
        // The law panel: each robbery and what became of it.
        LiveMoment {
            name: "",
            when: |w| {
                if robbed_since(w) < 2.0 {
                    return false;
                }
                let _ = call_api(w, "story.stop", json!({}));
                robbed_panel(w, Some("law"));
                robbed_mark(w)
            },
            camera: robbed_yard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r49_11_the_law_panel",
            when: |w| robbed_since(w) > 2.0,
            camera: robbed_yard_view,
            layout: story_layout,
        },
    ]);
    moments
}

// ------------------------------------------------------------------------- round 50: bouts

/// The arena moved into the courtyard for the bout shots: its middle (the ring is 6 m round,
/// as First Blood's rows say), and where the trainer stands, outside it (talking to them is
/// out of the ring, so a bout fought again waits for the player to step back in).
pub(super) const BOUT_ARENA: DVec3 = DVec3::new(3.0, 0.0, 9.0);
pub(super) const BOUT_TRAINER: &str = "Arena trainer";
pub(super) const BOUT_TRAINER_AT: DVec3 = DVec3::new(3.0, 0.0, 1.0);
pub(super) const BOUT_RING_M: f64 = 6.0;

/// Where the bout shots are: the last step's time, the line count a moment waits to grow
/// past, when the awaited line was first heard, the Story tab's side to keep in view, and the
/// player's blows (SHOT-ONLY: the editor has no player combat): whom at, what kind, how hard,
/// how often, and the last.
#[derive(Resource, Default)]
pub(super) struct BoutShot {
    pub(super) at: Option<f64>,
    /// How many lines each conversation and scene had at the last step (by run id).
    pub(super) said0: Option<Vec<(u64, usize)>>,
    pub(super) heard: Option<f64>,
    pub(super) panel: Option<&'static str>,
    pub(super) strike: Option<(&'static str, engine::world::DamageKind, f32)>,
    pub(super) last_blow: f64,
}

/// `editor --headless --size 2560x1440 --shots <dir> --script bout` (and `bout_before`):
/// First Blood in the courtyard, refereed (Round 50, research §55). The trainer signs the
/// player up; NPC AI's fighters (`npc.spawn`, fists, a sword, a sword and shield) are held at
/// their mark till the player is in the ring, set on the player at the trainer's call, and
/// yield, kneeling, before a blow could kill them; first blood ends the blades bout either way
/// (a loss, then fought again by asking the trainer); a blow at one who yielded is a foul.
/// The player's blows are the shot's own (SHOT-ONLY: the editor has no player combat), and
/// with no RPG the RPG's duellist mark isn't set. Before: the quest as it was, a bout won by
/// killing the fighter.
pub fn bout_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(
                world,
                editor,
                &root,
                &[("arena", [BOUT_ARENA.x, BOUT_ARENA.y, BOUT_ARENA.z], 8.0)],
            );
            bout_ring(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": 15.5, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(BoutShot {
            at: Some(now),
            ..Default::default()
        });
    };
    let director = std::sync::Arc::new(live_director_at(
        dir.clone(),
        bout_moments(before),
        "conversation",
    ));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(9.0, 3.4, 16.0), BOUT_ARENA + DVec3::Y * 0.8),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..3200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            if let Some(p) = w.get_resource::<BoutShot>().and_then(|s| s.panel) {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            bout_strike(w);
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The trainer (a stand-in body, someone to talk to) and the ring's posts, 6 m round.
pub(super) fn bout_ring(world: &mut World, editor: &mut Editor) {
    let trainer = editor::spawn_with(
        world,
        editor,
        BOUT_TRAINER.into(),
        vec![(
            "Talk",
            json!({"path": "", "node": "", "tags": ["trainer"], "verb": "Talk"}),
        )],
        Transform::from_translation(BOUT_TRAINER_AT).with_rotation(Quat::from_rotation_y(3.1)),
    );
    world.spawn((
        Name::new(format!("{BOUT_TRAINER} (stand-in body)")),
        Transform::from_xyz(0.0, 0.6, 0.0),
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(0x9a7040),
        ),
        ChildOf(trainer),
    ));
    for k in 0..16 {
        let a = k as f64 / 16.0 * std::f64::consts::TAU;
        let at = BOUT_ARENA + DVec3::new(a.cos(), 0.0, a.sin()) * BOUT_RING_M + DVec3::Y * 0.5;
        world.spawn((
            Name::new(format!("Ring post {}", k + 1)),
            Transform::from_translation(at),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: 0.07,
                    height: 1.0,
                    segments: 12,
                },
                StandardMaterial::hex(0x6b4a2a),
            ),
        ));
    }
}

pub(super) fn bout_mark(world: &mut World) -> bool {
    let now = law_now(world);
    let said = bout_all_said(world);
    let mut s = world.resource_mut::<BoutShot>();
    s.at = Some(now);
    s.heard = None;
    s.said0 = Some(said);
    true
}

pub(super) fn bout_since(world: &World) -> f64 {
    let now = law_now(world);
    now - world
        .get_resource::<BoutShot>()
        .and_then(|s| s.at)
        .unwrap_or(now)
}

pub(super) fn bout_panel(world: &mut World, panel: Option<&'static str>) {
    world.resource_mut::<BoutShot>().panel = panel;
}

/// Every conversation and scene kept (the story keeps only the last few finished ones), by
/// id, with the lines said in it.
pub(super) fn bout_runs(world: &mut World) -> Vec<(u64, Vec<String>)> {
    call_api(world, "story.state", json!({})).map_or(Vec::new(), |s| {
        s["all"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                let lines = r["lines"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| l["text"].as_str().map(str::to_string))
                    .collect();
                (r["id"].as_u64().unwrap_or(0), lines)
            })
            .collect()
    })
}

/// How many lines said so far in each conversation and scene, for [`bout_said_anew`].
pub(super) fn bout_all_said(world: &mut World) -> Vec<(u64, usize)> {
    bout_runs(world)
        .into_iter()
        .map(|(id, lines)| (id, lines.len()))
        .collect()
}

/// How many lines with any of `needles` in them were said since the last step: lines past
/// the count each conversation had then, and every line of a newer one.
pub(super) fn bout_said_anew(world: &mut World, needles: &[&str]) -> usize {
    let Some(before) = world.resource::<BoutShot>().said0.clone() else {
        return 0;
    };
    let newest = before.iter().map(|b| b.0).max().unwrap_or(0);
    bout_runs(world)
        .into_iter()
        .map(|(id, lines)| {
            let from = match before.iter().find(|b| b.0 == id) {
                Some(b) => b.1,
                None if id > newest => 0,
                None => lines.len(),
            };
            lines
                .iter()
                .skip(from)
                .filter(|t| needles.iter().any(|n| t.contains(n)))
                .count()
        })
        .sum()
}

/// `min` seconds after a line with `needle` in it was said anew (since the last step), or
/// `max` seconds after the last step.
pub(super) fn bout_heard(world: &mut World, needle: &str, min: f64, max: f64) -> bool {
    let now = law_now(world);
    if world.resource::<BoutShot>().heard.is_none() && bout_said_anew(world, &[needle]) > 0 {
        world.resource_mut::<BoutShot>().heard = Some(now);
    }
    let done = bout_since(world) > max
        || world
            .resource::<BoutShot>()
            .heard
            .is_some_and(|h| now - h > min);
    if done {
        bout_mark(world);
    }
    done
}

/// Either of two lines (a node's variants) heard anew.
pub(super) fn bout_heard_either(world: &mut World, a: &str, b: &str, min: f64, max: f64) -> bool {
    let now = law_now(world);
    if world.resource::<BoutShot>().heard.is_none() && bout_said_anew(world, &[a, b]) > 0 {
        world.resource_mut::<BoutShot>().heard = Some(now);
    }
    let done = bout_since(world) > max
        || world
            .resource::<BoutShot>()
            .heard
            .is_some_and(|h| now - h > min);
    if done {
        bout_mark(world);
    }
    done
}

/// Talks to the trainer (the shared talk), the Story tab on the side jobs' file.
pub(super) fn bout_talk(world: &mut World) -> bool {
    if bout_since(world) < 2.0 || !standing_talk(world, BOUT_TRAINER) {
        return false;
    }
    crate::story::open(world, "dialogue/shared/jobs.yarn");
    bout_panel(world, None);
    bout_mark(world)
}

pub(super) fn bout_choose(world: &mut World, start: &str, card: &str) -> bool {
    if !choose_option(world, start) {
        return false;
    }
    if !card.is_empty() {
        crate::story::focus(world, card);
    }
    bout_mark(world)
}

/// The fighter of bout `n` once NPC AI has them: the player put in the ring before them, the
/// Story tab on the bouts (the quest card on the old build) and the player's blows set.
pub(super) fn bout_fighter_in(
    world: &mut World,
    n: u32,
    strike: Option<(&'static str, engine::world::DamageKind, f32)>,
) -> bool {
    let name = format!("Bout fighter {n}");
    let Some(f) = named_entity(world, &name) else {
        return false;
    };
    if bout_since(world) < 1.0 {
        return false;
    }
    let at = world
        .get::<Transform>(f)
        .map_or(BOUT_ARENA, |t| t.translation);
    let me = at + DVec3::new(1.6, 0.0, 1.9);
    fence_put_player(world, DVec3::new(me.x, 0.88, me.z), at);
    let _ = call_api(world, "story.stop", json!({}));
    crate::story::open(world, "quests/first_blood.quest");
    bout_panel(world, Some("bouts"));
    world.resource_mut::<BoutShot>().strike = strike;
    bout_mark(world)
}

/// The bout going on (the referee's): its phase and how it ended, else "" (none, or the old
/// build).
pub(super) fn bout_phase(world: &mut World) -> (String, String) {
    call_api(world, "story.bout", json!({})).map_or((String::new(), String::new()), |s| {
        (
            s["now"]["phase"].as_str().unwrap_or_default().to_string(),
            s["now"]["how"].as_str().unwrap_or_default().to_string(),
        )
    })
}

/// A fighter's health and most, as NPC AI keeps it.
pub(super) fn bout_health(world: &mut World, name: &str) -> Option<(f64, f64, bool)> {
    let e = named_entity(world, name)?;
    let get = world
        .get_resource::<TypeRegistry>()?
        .component("NpcVitals")?
        .get;
    let v = get(world, e)?;
    Some((
        v["health"].as_f64()?,
        v["max_health"].as_f64().unwrap_or(100.0),
        v["downed"].as_bool().unwrap_or(false),
    ))
}

/// One of the player's blows (SHOT-ONLY), at whoever they strike at.
pub(super) fn bout_blow(world: &mut World, at: &str, kind: engine::world::DamageKind, amount: f32) {
    let (Some(me), Some(f)) = (
        engine_script::quest_world::player(world),
        named_entity(world, at),
    ) else {
        return;
    };
    let p = world
        .get::<Transform>(me)
        .map_or(DVec3::ZERO, |t| t.translation);
    let q = world
        .get::<Transform>(f)
        .map_or(DVec3::ZERO, |t| t.translation);
    let dir = DVec3::new(q.x - p.x, 0.0, q.z - p.z)
        .try_normalize()
        .unwrap_or(DVec3::X)
        .as_vec3();
    world.write_message(engine::world::DamageEvent {
        target: f,
        amount,
        kind,
        point: q + DVec3::Y * 1.3,
        impulse: dir * amount * 2.0,
        source: Some(me),
    });
    world.resource_mut::<BoutShot>().last_blow = law_now(world);
}

/// The fighter's cut at the player (SHOT-ONLY): the editor has no RPG, so the player's capsule
/// takes no blows from NPC AI's fighters; the shot writes the cut they would have landed.
pub(super) fn bout_cut_player(world: &mut World, from: &str, amount: f32) {
    let (Some(me), Some(f)) = (
        engine_script::quest_world::player(world),
        named_entity(world, from),
    ) else {
        return;
    };
    let p = world
        .get::<Transform>(me)
        .map_or(DVec3::ZERO, |t| t.translation);
    let q = world
        .get::<Transform>(f)
        .map_or(DVec3::ZERO, |t| t.translation);
    let dir = DVec3::new(p.x - q.x, 0.0, p.z - q.z)
        .try_normalize()
        .unwrap_or(DVec3::X)
        .as_vec3();
    world.write_message(engine::world::DamageEvent {
        target: me,
        amount,
        kind: engine::world::DamageKind::Slash,
        point: p + DVec3::Y * 1.2,
        impulse: dir * amount * 2.0,
        source: Some(f),
    });
}

/// The player's blows while the shot sets them going: up to the fighter (1.6 m/s), a blow a
/// second once in reach.
pub(super) fn bout_strike(world: &mut World) {
    let Some((who, kind, amount)) = world.get_resource::<BoutShot>().and_then(|s| s.strike) else {
        return;
    };
    let (Some(me), Some(f)) = (
        engine_script::quest_world::player(world),
        named_entity(world, who),
    ) else {
        return;
    };
    let dt = world
        .get_resource::<Time>()
        .map_or(0.0, |t| t.delta_secs_f64());
    let p = world
        .get::<Transform>(me)
        .map_or(DVec3::ZERO, |t| t.translation);
    let q = world
        .get::<Transform>(f)
        .map_or(DVec3::ZERO, |t| t.translation);
    let d = DVec3::new(q.x - p.x, 0.0, q.z - p.z);
    if let Some(mut t) = world.get_mut::<Transform>(me) {
        if d.length() > 1.3 {
            t.translation += d.normalize() * (1.6 * dt).min(d.length() - 1.3);
        }
        t.rotation = Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32);
    }
    let last = world.resource::<BoutShot>().last_blow;
    if d.length() < 1.9 && law_now(world) - last >= 1.0 && bout_fair_game(world) {
        bout_blow(world, who, kind, amount);
    }
}

/// The bout is on and the fighter hasn't yielded: a fair player stops striking at the yield.
/// The old build has no referee (no `story.bout`): there the blows go on.
pub(super) fn bout_fair_game(world: &mut World) -> bool {
    let Ok(s) = call_api(world, "story.bout", json!({})) else {
        return true;
    };
    let n = &s["now"];
    let down = match (n["health"].as_f64(), n["yields_at"].as_f64()) {
        (Some(h), Some(y)) => h <= y,
        _ => false,
    };
    n["phase"] == "fight" && !down
}

/// The player a step from the fighter on the ring's side of them, in the ring (a fighter held
/// at a mark by the ring's edge left the player outside it, and the bout waiting).
pub(super) fn bout_close_in(world: &mut World, fighter: &str) {
    let Some(f) = named_entity(world, fighter) else {
        return;
    };
    let at = world
        .get::<Transform>(f)
        .map_or(BOUT_ARENA, |t| t.translation);
    let centre = call_api(world, "story.bout", json!({}))
        .ok()
        .and_then(|s| {
            let c = s["now"]["centre"].as_array()?.clone();
            Some(DVec3::new(c.first()?.as_f64()?, 0.0, c.get(2)?.as_f64()?))
        })
        .unwrap_or(BOUT_ARENA);
    let inward = DVec3::new(centre.x - at.x, 0.0, centre.z - at.z)
        .try_normalize()
        .unwrap_or(DVec3::X);
    let me = at + inward * 1.4;
    fence_put_player(world, DVec3::new(me.x, 0.88, me.z), at);
    engine::core::log::info!("bout shot: {fighter} at {at:.1}, the player put at {me:.1}");
}

pub(super) fn bout_stop_striking(world: &mut World) {
    world.resource_mut::<BoutShot>().strike = None;
}

/// The ring from outside it, the trainer on the far side.
pub(super) fn bout_wide_view(_: &mut World) -> (DVec3, DVec3) {
    (
        BOUT_ARENA + DVec3::new(6.5, 3.4, 7.5),
        BOUT_ARENA + DVec3::new(-0.3, 0.7, -1.4),
    )
}

/// The player and the fighter side on, the trainer behind when it can be.
pub(super) fn bout_pair_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let name = call_api(world, "story.bout", json!({}))
        .ok()
        .and_then(|s| s["now"]["with"].as_str().map(str::to_string))
        .or_else(|| {
            (1..=3)
                .rev()
                .map(|n| format!("Bout fighter {n}"))
                .find(|n| named_entity(world, n).is_some())
        })
        .unwrap_or_default();
    let q = named_entity(world, &name)
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(BOUT_ARENA);
    let (from, at) = side_on(p, q, BOUT_TRAINER_AT);
    (from + DVec3::Y * 0.2, at + DVec3::Y * 0.1)
}

pub(super) fn bout_moments(before: bool) -> Vec<LiveMoment> {
    use engine::world::DamageKind::{Blunt, Slash};
    let shot = |after: &'static str, b: &'static str| if before { b } else { after };
    let mut moments = vec![
        // The trainer: "I want to fight in the arena."
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && bout_talk(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                standing_greeted(w) && bout_choose(w, "I want to fight in the arena.", "Bouts")
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r50_00_sign_up", "r50b_00_sign_up"),
            when: |w| bout_heard(w, "Three bouts.", 1.5, 15.0),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| bout_choose(w, "Sign me up.", ""),
            camera: standing_view,
            layout: story_layout,
        },
    ];
    if before {
        moments.extend([
            // The old quest: the fighter (claws for fists) beaten till dead.
            LiveMoment {
                name: "",
                when: |w| bout_fighter_in(w, 1, Some(("Bout fighter 1", Blunt, 18.0))),
                camera: bout_pair_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "r50b_01_fists",
                when: |w| {
                    bout_health(w, "Bout fighter 1").is_some_and(|h| h.0 <= 50.0)
                        || bout_since(w) > 40.0
                },
                camera: bout_pair_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "r50b_02_killed",
                when: |w| {
                    let gone = bout_health(w, "Bout fighter 1").is_none_or(|h| h.2);
                    if gone && w.resource::<BoutShot>().heard.is_none() {
                        let now = law_now(w);
                        w.resource_mut::<BoutShot>().heard = Some(now);
                    }
                    let now = law_now(w);
                    let done = w
                        .resource::<BoutShot>()
                        .heard
                        .is_some_and(|h| now - h > 1.5)
                        || bout_since(w) > 40.0;
                    if done {
                        bout_stop_striking(w);
                        bout_mark(w);
                    }
                    done
                },
                camera: bout_pair_view,
                layout: story_layout,
            },
            LiveMoment {
                name: "",
                when: |w| bout_fighter_in(w, 2, Some(("Bout fighter 2", Slash, 14.0))),
                camera: bout_pair_view,
                layout: story_layout,
            },
            // First blood drawn, and the fight goes on.
            LiveMoment {
                name: "r50b_03_blades_go_on",
                when: |w| {
                    bout_health(w, "Bout fighter 2").is_some_and(|h| h.0 <= 60.0)
                        || bout_since(w) > 40.0
                },
                camera: bout_pair_view,
                layout: story_layout,
            },
        ]);
        return moments;
    }
    moments.extend([
        // Bout 1, fists: to their marks, the call, the blows, the yield.
        LiveMoment {
            name: "",
            when: |w| bout_fighter_in(w, 1, None),
            camera: bout_wide_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_01_marks",
            when: |w| bout_heard_either(w, "To your marks.", "Fighters, to your marks.", 1.0, 20.0),
            camera: bout_wide_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_02_fight",
            when: |w| {
                let done = bout_heard_either(w, "Fight!", "Go!", 1.2, 20.0);
                if done {
                    w.resource_mut::<BoutShot>().strike = Some(("Bout fighter 1", Blunt, 18.0));
                }
                done
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_03_blows",
            when: |w| {
                bout_health(w, "Bout fighter 1").is_some_and(|h| h.0 <= 50.0)
                    || bout_since(w) > 40.0
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_04_yields",
            when: |w| {
                let done = bout_heard(w, "yield", 1.6, 40.0);
                if done {
                    bout_stop_striking(w);
                }
                done
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        // Bout 2, blades: cut first, lost; fought again; first blood to the player.
        LiveMoment {
            name: "",
            when: |w| bout_fighter_in(w, 2, None),
            camera: bout_pair_view,
            layout: story_layout,
        },
        // NPC AI's fighter cuts first; in the editor (no RPG) the shot writes its cut.
        LiveMoment {
            name: "",
            when: |w| {
                let (phase, _) = bout_phase(w);
                if phase == "over" {
                    return bout_mark(w);
                }
                if phase != "fight" {
                    return bout_since(w) > 30.0 && bout_mark(w);
                }
                if bout_since(w) > 7.0 {
                    bout_cut_player(w, "Bout fighter 2", 9.0);
                    return bout_mark(w);
                }
                false
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_05_cut",
            when: |w| bout_heard(w, "First blood to Bout fighter 2", 1.2, 20.0),
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: bout_talk,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| standing_greeted(w) && bout_choose(w, "Let me go again.", "BoutAgain"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_06_again",
            when: |w| bout_heard(w, "Again? Get your breath back", 1.5, 15.0),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                let ok = bout_fighter_in(w, 2, None);
                if ok {
                    // Close in before the call.
                    bout_close_in(w, "Bout fighter 2");
                }
                ok
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                if bout_phase(w).0 != "fight" {
                    return bout_since(w) > 30.0;
                }
                bout_blow(w, "Bout fighter 2", Slash, 14.0);
                bout_mark(w)
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_07_first_blood",
            when: |w| bout_heard(w, "First blood to you", 1.2, 20.0),
            camera: bout_pair_view,
            layout: story_layout,
        },
        // Bout 3, anything goes: the fighter yields; a blow after the call is a foul.
        LiveMoment {
            name: "",
            when: |w| bout_fighter_in(w, 3, None),
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                let (phase, _) = bout_phase(w);
                if phase == "waiting" && bout_since(w) > 1.5 {
                    bout_close_in(w, "Bout fighter 3");
                }
                let done = phase == "fight";
                if done {
                    w.resource_mut::<BoutShot>().strike = Some(("Bout fighter 3", Slash, 22.0));
                    bout_mark(w);
                }
                done || bout_since(w) > 30.0
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_08_yields",
            when: |w| {
                let done = bout_heard(w, "yield", 1.4, 40.0);
                if done {
                    bout_stop_striking(w);
                }
                done
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                if bout_since(w) < 0.6 {
                    return false;
                }
                bout_blow(w, "Bout fighter 3", Blunt, 4.0);
                bout_mark(w)
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_09_foul",
            when: |w| bout_heard(w, "Foul!", 1.5, 20.0),
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: bout_talk,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| standing_greeted(w) && bout_choose(w, "Let me go again.", "BoutAgain"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_10_fight_clean",
            when: |w| bout_heard(w, "Fight clean this time", 1.5, 15.0),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| bout_fighter_in(w, 3, None),
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                let (phase, _) = bout_phase(w);
                if phase == "waiting" && bout_since(w) > 1.5 {
                    bout_close_in(w, "Bout fighter 3");
                }
                let done = phase == "fight";
                if done {
                    w.resource_mut::<BoutShot>().strike = Some(("Bout fighter 3", Slash, 22.0));
                    bout_mark(w);
                }
                done || bout_since(w) > 30.0
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                let done = bout_heard(w, "yield", 0.5, 40.0);
                if done {
                    bout_stop_striking(w);
                }
                done
            },
            camera: bout_pair_view,
            layout: story_layout,
        },
        // The ring cleared: the quest at "Collect from the trainer", the bouts fought.
        LiveMoment {
            name: "r50_11_bouts",
            when: |w| {
                let paid = call_api(w, "story.quests", json!({})).is_ok_and(|q| {
                    q.as_array().into_iter().flatten().any(|q| {
                        q["id"] == "first_blood"
                            && q["active"]
                                .as_array()
                                .is_some_and(|a| a.iter().any(|s| s == "paid"))
                    })
                });
                (paid && bout_since(w) > 1.0) || bout_since(w) > 30.0
            },
            camera: bout_wide_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                bout_panel(w, Some("play first_blood"));
                bout_mark(w)
            },
            camera: bout_wide_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r50_12_quest",
            when: |w| bout_since(w) > 1.0,
            camera: bout_wide_view,
            layout: story_layout,
        },
    ]);
    moments
}

// ------------------------------------------------------------- round 51: disguises

/// The disguise shots' state: when the last step was taken (law clock seconds), the Story
/// tab's side to keep in view (else the conversation), whether this is the before build's run,
/// the lines the newest conversation had said when the step was taken, and whether law.yarn
/// was opened for the watchman's stop.
#[derive(Resource, Default)]
pub(super) struct DisguiseShot {
    pub(super) at: Option<f64>,
    pub(super) panel: Option<&'static str>,
    pub(super) before: bool,
    pub(super) said: usize,
    pub(super) halt: bool,
}

/// `editor --headless --size 2560x1440 --shots <dir> --script disguise`: round 51, disguises,
/// in the law shots' market yard by day. Imke Dunmore (the fence; one of the Tangle is known
/// to her) offers A Borrowed Coat and lends a watch coat. In it Maud, who distrusts the
/// player, answers the coat ("Yes, watchman?"), and the watchman, who distrusts them too,
/// takes them for one of the watch and hands over the seizure ledger on a lie (its check
/// counting how good the coat is). Ilse half knows the face ("Do I know you?") and a lie talks
/// her past it; the watchman's own "Do I know you?" goes wrong, and he sees through the coat:
/// impersonating the watch, charged, and he stops them for it. Then the disguise and law
/// panels. NPC AI's words
/// (`suspicious`) are written by the shot at set times, its own suspicion held quiet
/// (SHOT-ONLY), and the coat goes on with the game's word as the RPG would say it.
/// `disguise_before`: the same steps with the story as it was before this round (run with that
/// build): the coat changes nothing anyone says.
pub fn disguise_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            fence_wagon(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 10.0;
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": hour, "day_of_year": 165.0, "hours_per_second": 0.0}),
            );
        }
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 165.0,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        standing_stand_in_rpg(world);
        standing_regard(world);
        // One of the Tangle (SHOT-ONLY: as the RPG's `rank_thieves_guild`), and Imke knows
        // them for it already (as round 48's talk with her left it).
        let _ = call_api(
            world,
            "story.facts",
            json!({"set": {"rank_thieves_guild": 1}}),
        );
        let _ = call_api(
            world,
            "story.law",
            json!({"act": "fence_known", "fence": FENCE_NAME}),
        );
        // NPC AI's suspicion held (SHOT-ONLY): the shot writes its words at set times.
        if let Some(mut d) = world.get_resource_mut::<engine_npc::disguise::Disguises>() {
            d.quiet = true;
        }
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(DisguiseShot {
            before,
            ..Default::default()
        });
        world.resource_mut::<crate::story::StoryTab>().scroll_to = Some("conversation".into());
    };
    let director = std::sync::Arc::new(live_director_at(
        dir.clone(),
        disguise_moments(before),
        "conversation",
    ));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(1.0, 2.4, 5.5), LAW_STALL + DVec3::Y * 0.8),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..3200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            if let Some(p) = w.get_resource::<DisguiseShot>().and_then(|s| s.panel) {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

pub(super) fn disguise_before(world: &World) -> bool {
    world
        .get_resource::<DisguiseShot>()
        .is_some_and(|s| s.before)
}

/// A step taken now: its time, and the lines said so far (said anew past them).
pub(super) fn disguise_mark(world: &mut World) -> bool {
    let now = law_now(world);
    let said = fence_said(world).len();
    let mut s = world.resource_mut::<DisguiseShot>();
    s.at = Some(now);
    s.said = said;
    true
}

pub(super) fn disguise_since(world: &World) -> f64 {
    let now = law_now(world);
    now - world
        .get_resource::<DisguiseShot>()
        .and_then(|s| s.at)
        .unwrap_or(now)
}

/// Whether the newest conversation has said a line starting `needle` since the step.
pub(super) fn disguise_said(world: &mut World, needle: &str) -> bool {
    let from = world.resource::<DisguiseShot>().said;
    fence_said(world)
        .iter()
        .skip(from)
        .any(|l| l.starts_with(needle))
}

/// Picks the option starting `start` (a skill check on it forced to pass or fail, as the
/// API's own `pass` does; SHOT-ONLY: the editor has no RPG skills to roll).
pub(super) fn disguise_choose(world: &mut World, start: &str, pass: Option<bool>) -> bool {
    if !law_options(world) {
        return false;
    }
    let options = call_api(world, "story.state", json!({}))
        .map(|s| s["current"]["options"].clone())
        .unwrap_or_default();
    let Some(pick) = options.as_array().and_then(|o| {
        o.iter()
            .position(|t| t.as_str().is_some_and(|t| t.starts_with(start)))
    }) else {
        return false;
    };
    let mut args = json!({"index": pick + 1});
    if let Some(p) = pass {
        args["pass"] = json!(p);
    }
    if call_api(world, "story.choose", args).is_err() {
        return false;
    }
    disguise_mark(world)
}

/// The talk's options are up (or it waited long enough).
pub(super) fn disguise_options(world: &mut World) -> bool {
    (law_options(world) && disguise_since(world) > 2.0) || disguise_since(world) > 20.0
}

/// The game's word that the coat went on (the RPG's, when clothes go on; written by the shot
/// in both builds: the story before this round paid it no heed).
pub(super) fn disguise_coat_on(world: &mut World) {
    let me = engine_script::quest_world::player(world);
    world.write_message(engine::world::StoryEvent {
        kind: "disguise".into(),
        actor: me,
        item: "watch".into(),
        amount: 0.75,
        ..Default::default()
    });
}

/// NPC AI's villager `who` half sure of the face (`suspicious`), the player before them.
pub(super) fn disguise_suspicious(world: &mut World, who: &str) -> bool {
    let Some(e) = named_entity(world, who) else {
        return false;
    };
    let Some(at) = world.get::<Transform>(e).map(|t| t.translation) else {
        return false;
    };
    let _ = call_api(world, "story.stop", json!({}));
    let toward_yard = DVec3::new(2.0 - at.x, 0.0, 4.0 - at.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let me = DVec3::new(at.x, 0.6, at.z) + toward_yard * 1.4;
    fence_put_player(world, me, at);
    let player = engine_script::quest_world::player(world);
    world.write_message(engine::world::StoryEvent {
        kind: "suspicious".into(),
        actor: player,
        target: Some(e),
        item: "watch".into(),
        ..Default::default()
    });
    crate::story::open(world, "dialogue/shared/disguise.yarn");
    disguise_mark(world)
}

/// Opens the shared talk with `who` (the player before them).
pub(super) fn disguise_talk(world: &mut World, who: &str) -> bool {
    if !standing_talk(world, who) {
        return false;
    }
    if !disguise_before(world) {
        crate::story::open(world, "dialogue/shared/disguise.yarn");
    }
    disguise_mark(world)
}

pub(super) fn disguise_show(world: &mut World, panel: Option<&'static str>) -> bool {
    world.resource_mut::<DisguiseShot>().panel = panel;
    disguise_mark(world)
}

/// The disguise shots' moments (round 51).
pub(super) fn disguise_moments(before: bool) -> Vec<LiveMoment> {
    let shot = |after: &'static str, b: &'static str| if before { b } else { after };
    let only_after = |after: &'static str| if before { "" } else { after };
    vec![
        // Imke at her wagon: what she'll talk of.
        LiveMoment {
            name: "",
            when: |w| {
                if law_clock(w) < 3.0 {
                    return false;
                }
                let _ = call_api(w, "story.stop", json!({}));
                fence_put_player(w, FENCE_STOP, FENCE_SPOT);
                fence_talk(w, FENCE_NAME, "dialogue/shared/fence.yarn");
                if !disguise_before(w) {
                    crate::story::open(w, "dialogue/shared/disguise.yarn");
                    crate::story::focus(w, "CoatJob");
                }
                disguise_mark(w)
            },
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r51_00_the_job", "r51b_00_the_job"),
            when: |w| {
                if !disguise_before(w) && law_options(w) {
                    crate::story::focus(w, "CoatJob");
                }
                disguise_options(w)
            },
            camera: fence_view,
            layout: story_layout,
        },
        // "Have you work...": the job, taken.
        LiveMoment {
            name: "",
            when: |w| {
                disguise_before(w)
                    || disguise_choose(w, "Have you work", None)
                    || disguise_since(w) > 10.0
            },
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                disguise_before(w)
                    || disguise_choose(w, "I'll fetch it.", None)
                    || disguise_since(w) > 20.0
            },
            camera: fence_view,
            layout: story_layout,
        },
        // The coat on (her topic stands in for the RPG's clothes).
        LiveMoment {
            name: "",
            when: |w| {
                disguise_before(w)
                    || disguise_choose(w, "(Take the borrowed watch coat.)", None)
                    || disguise_since(w) > 20.0
            },
            camera: fence_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r51_01_coat_on"),
            when: |w| {
                if disguise_before(w) {
                    return true;
                }
                (disguise_said(w, "Suits you.") && disguise_since(w) > 1.5)
                    || disguise_since(w) > 20.0
            },
            camera: fence_view,
            layout: story_layout,
        },
        // Maud, who distrusts them: the coat, not the face.
        LiveMoment {
            name: "",
            when: |w| {
                disguise_coat_on(w);
                disguise_show(w, None);
                disguise_talk(w, "Maud")
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r51_02_maud", "r51b_02_maud"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        // The watchman, who distrusts them too: one of the watch.
        LiveMoment {
            name: "",
            when: |w| disguise_talk(w, "Watchman Aldo"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r51_03_the_watch", "r51b_03_the_watch"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        // The seizure ledger, on a lie (the coat counted in its check).
        LiveMoment {
            name: "",
            when: |w| {
                disguise_before(w)
                    || disguise_choose(w, "The reeve wants", None)
                    || disguise_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r51_04_the_ledger"),
            when: |w| disguise_before(w) || disguise_options(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                disguise_before(w)
                    || disguise_choose(w, "Since the caravans", Some(true))
                    || disguise_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                disguise_before(w)
                    || (disguise_said(w, "Ha. Here, take it") && disguise_since(w) > 1.0)
                    || disguise_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // Ilse half knows the face: "Do I know you?" (NPC AI's word). Before: she greets
        // them warmly, through the coat.
        LiveMoment {
            name: "",
            when: |w| {
                if disguise_before(w) {
                    disguise_suspicious(w, "Ilse");
                    disguise_talk(w, "Ilse")
                } else {
                    disguise_suspicious(w, "Ilse")
                }
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r51_05_do_i_know_you", "r51b_05_do_i_know_you"),
            when: |w| {
                if disguise_before(w) {
                    standing_greeted(w)
                } else {
                    disguise_options(w)
                }
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                disguise_before(w)
                    || disguise_choose(w, "You've mistaken me", Some(true))
                    || disguise_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r51_06_talked_past"),
            when: |w| {
                if disguise_before(w) {
                    return true;
                }
                let said = disguise_said(w, "Must have.");
                if said && w.resource::<DisguiseShot>().panel.is_none() {
                    w.resource_mut::<DisguiseShot>().panel = Some("disguise");
                }
                (said && disguise_since(w) > 1.5) || disguise_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // The watchman's own "Do I know you?": the lie goes wrong, and he sees through it.
        LiveMoment {
            name: "",
            when: |w| {
                disguise_before(w) || {
                    w.resource_mut::<DisguiseShot>().panel = None;
                    disguise_suspicious(w, "Watchman Aldo")
                }
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                disguise_before(w)
                    || (disguise_since(w) > 2.0
                        && disguise_choose(w, "You've mistaken me", Some(false)))
                    || disguise_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r51_07_seen_through"),
            when: |w| {
                if disguise_before(w) {
                    return true;
                }
                (disguise_said(w, "No. I know you") && disguise_since(w) > 1.5)
                    || disguise_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // The hue raised (NPC AI's watch told the face): the watchman stops them for it.
        LiveMoment {
            name: "",
            when: |w| disguise_before(w) || disguise_mark(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r51_08_stopped"),
            when: |w| {
                if disguise_before(w) {
                    return true;
                }
                let stopped = w
                    .get_resource::<engine_script::bounty::Law>()
                    .is_some_and(|l| l.stop.is_some());
                // The watchman's talk is law.yarn's: the conversation panel shows this file's.
                if stopped && !w.resource::<DisguiseShot>().halt {
                    w.resource_mut::<DisguiseShot>().halt = true;
                    crate::story::open(w, "dialogue/shared/law.yarn");
                    crate::story::focus(w, "Halt");
                }
                (stopped && law_options(w) && disguise_since(w) > 1.0) || disguise_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // What the story keeps: the disguise, and the law's charge.
        LiveMoment {
            name: "",
            when: |w| disguise_before(w) || disguise_show(w, Some("disguise")),
            camera: standing_yard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r51_09_the_disguise"),
            when: |w| disguise_before(w) || disguise_since(w) > 1.5,
            camera: standing_yard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| disguise_before(w) || disguise_show(w, Some("law")),
            camera: standing_yard_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r51_10_the_law"),
            when: |w| disguise_before(w) || disguise_since(w) > 1.5,
            camera: standing_yard_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------- round 52: witnesses who see wrong

/// The case shots' state: when the last step was taken (law clock seconds), the Story tab's
/// side to keep in view (else the conversation), whether this is the before build's run, the
/// file the conversation's lines are in (to open in the Story tab), and the lines said when
/// the step was taken.
#[derive(Resource, Default)]
pub(super) struct CaseShot {
    pub(super) at: Option<f64>,
    pub(super) panel: Option<&'static str>,
    pub(super) before: bool,
    pub(super) said: usize,
}

/// Where the player stands to talk to Pip through the cell's barred door.
pub(super) const CASE_AT_BARS: DVec3 = DVec3::new(-5.1, 0.6, -2.0);
/// Where the player stands off at the start, clear of Ilse's stall (its clues are noticed
/// within 2.5 and 3.5 m).
pub(super) const CASE_AWAY: DVec3 = DVec3::new(7.5, 0.6, 9.0);
/// Where the player looks round Ilse's stall, behind it.
pub(super) const CASE_STALL_FEET: DVec3 = DVec3::new(0.2, 0.6, -0.4);

/// `editor --headless --size 2560x1440 --shots <dir> --script case`: round 52, witnesses who
/// see wrong, in the law shots' market yard by day. Named at Dusk opens its case (the quest
/// started outright: the shot has no Valley opening): Ilse's red cloth went off her stall at
/// half past six the evening before, and old Agnes swears she saw Pip run with it from her
/// step, 31 m off in about 6 lux (the places file's widow's step, a STAND-IN POSITION outside
/// the courtyard). Pip is in the lockup for the noon court. Maud (Pip's household) and Pip
/// say so; Agnes, asked, says where she stood and why it's like Pip; doubted (the check
/// counting the 31 m and the dark; forced to pass, SHOT-ONLY: the editor has no RPG skills)
/// she won't swear to it, and the watchman lets Pip go. At the stall the flour and the print
/// are found, Edda owns up and goes to the watch. Then the case panel. `case_before`: the same
/// steps with the story as it was before this round (run with that build): no case, nobody
/// held, everyone greets the player as on any day.
pub fn case_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 10.0;
        let sky = world
            .resource::<TypeRegistry>()
            .resource("Sky")
            .map(|r| r.patch);
        if let Some(patch) = sky {
            let _ = patch(
                world,
                json!({"hour": hour, "day_of_year": 80.0, "hours_per_second": 0.0}),
            );
        }
        // The equinox: dusk at half past six is about 6 lux on open ground.
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        standing_stand_in_rpg(world);
        // Clear of the stall before the case opens (its clues are found by walking up).
        let away = CASE_AWAY;
        fence_put_player(world, away, LAW_STALL);
        let _ = call_api(world, "story.quests", json!({}));
        let _ = call_api(world, "story.quests", json!({"start": "named_at_dusk"}));
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: (!before).then_some("case"),
            ..Default::default()
        });
        world.resource_mut::<crate::story::StoryTab>().scroll_to = Some("case".into());
    };
    let director = std::sync::Arc::new(live_director_at(
        dir.clone(),
        case_moments(before),
        "conversation",
    ));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(1.0, 2.4, 5.5), LAW_STALL + DVec3::Y * 0.8),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..3200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

pub(super) fn case_before(world: &World) -> bool {
    world.get_resource::<CaseShot>().is_some_and(|s| s.before)
}

/// A step taken now: its time, and the lines said so far.
pub(super) fn case_mark(world: &mut World) -> bool {
    let now = law_now(world);
    let said = fence_said(world).len();
    let mut s = world.resource_mut::<CaseShot>();
    s.at = Some(now);
    s.said = said;
    true
}

pub(super) fn case_since(world: &World) -> f64 {
    let now = law_now(world);
    now - world
        .get_resource::<CaseShot>()
        .and_then(|s| s.at)
        .unwrap_or(now)
}

/// Whether the newest conversation has said a line starting `needle` since the step.
pub(super) fn case_said(world: &mut World, needle: &str) -> bool {
    let from = world.resource::<CaseShot>().said;
    fence_said(world)
        .iter()
        .skip(from)
        .any(|l| l.starts_with(needle))
}

/// Picks the option (or topic) starting `start`, its check forced to `pass` (SHOT-ONLY).
pub(super) fn case_choose(world: &mut World, start: &str, pass: Option<bool>) -> bool {
    if !law_options(world) {
        return false;
    }
    let options = call_api(world, "story.state", json!({}))
        .map(|s| s["current"]["options"].clone())
        .unwrap_or_default();
    let Some(pick) = options.as_array().and_then(|o| {
        o.iter()
            .position(|t| t.as_str().is_some_and(|t| t.starts_with(start)))
    }) else {
        return false;
    };
    let mut args = json!({"index": pick + 1});
    if let Some(p) = pass {
        args["pass"] = json!(p);
    }
    if call_api(world, "story.choose", args).is_err() {
        return false;
    }
    case_mark(world)
}

/// The talk is back at its options a moment after the step (or waited long enough).
pub(super) fn case_options(world: &mut World) -> bool {
    (law_options(world) && case_since(world) > 2.0) || case_since(world) > 20.0
}

/// The line starting `needle` said and the options back (or waited long enough).
pub(super) fn case_heard(world: &mut World, needle: &str) -> bool {
    (case_said(world, needle) && law_options(world) && case_since(world) > 1.5)
        || case_since(world) > 20.0
}

/// The shared talk with `who` (the player before them), the Story tab on case.yarn where
/// their greeting and topics are (the conversation shown is the open file's).
pub(super) fn case_talk(world: &mut World, who: &str) -> bool {
    if !standing_talk(world, who) {
        return false;
    }
    if !case_before(world) {
        crate::story::open(world, "dialogue/shared/case.yarn");
    }
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Pip through the cell's bars (in the lockup since the case opened; before this round,
/// wherever Pip is).
pub(super) fn case_talk_to_pip(world: &mut World) -> bool {
    let Some(e) = named_entity(world, "Pip") else {
        return false;
    };
    let at = world
        .get::<Transform>(e)
        .map(|t| t.translation)
        .unwrap_or(LAW_CELL);
    if case_before(world) {
        return case_talk(world, "Pip");
    }
    fence_put_player(world, CASE_AT_BARS, at);
    fence_talk(world, "Pip", "dialogue/shared/case.yarn");
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Pip through the bars (before this round: wherever Pip stands, the cell empty).
pub(super) fn case_pip_view(world: &mut World) -> (DVec3, DVec3) {
    if case_before(world) {
        standing_view(world)
    } else {
        law_cell_view(world)
    }
}

pub(super) fn case_show(world: &mut World, panel: Option<&'static str>) -> bool {
    world.resource_mut::<CaseShot>().panel = panel;
    case_mark(world)
}

/// The yard toward the lockup: the cell, the guard room and the yard's corner.
pub(super) fn case_lockup_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(1.5, 4.2, 4.5), DVec3::new(-4.2, 0.6, -2.8))
}

/// The player behind Ilse's stall, looking it over.
pub(super) fn case_stall_view(_: &mut World) -> (DVec3, DVec3) {
    (
        LAW_STALL + DVec3::new(2.6, 2.2, 3.2),
        LAW_STALL + DVec3::new(-0.3, 0.6, -0.6),
    )
}

/// The case shots' moments (round 52).
pub(super) fn case_moments(before: bool) -> Vec<LiveMoment> {
    let shot = |after: &'static str, b: &'static str| if before { b } else { after };
    let only_after = |after: &'static str| if before { "" } else { after };
    vec![
        // Pip in the lockup, held for the noon court on Agnes's word; the case panel.
        LiveMoment {
            name: shot("r52_00_held", "r52b_00_held"),
            when: |w| law_clock(w) > 4.0,
            camera: law_cell_view,
            layout: story_layout,
        },
        // Maud: her child is in the lockup.
        LiveMoment {
            name: "",
            when: |w| case_talk(w, "Maud"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r52_01_maud", "r52b_01_maud"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || case_choose(w, "What happened?", None) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r52_02_what_happened"),
            when: |w| case_before(w) || case_options(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || case_choose(w, "I'll find out", None) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // Pip, through the bars.
        LiveMoment {
            name: "",
            when: case_talk_to_pip,
            camera: case_pip_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r52_03_pip", "r52b_03_pip"),
            when: standing_greeted,
            camera: case_pip_view,
            layout: story_layout,
        },
        // Agnes: she saw Pip, plain as day.
        LiveMoment {
            name: "",
            when: |w| case_talk(w, "Agnes"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r52_04_agnes", "r52b_04_agnes"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || case_choose(w, "About a bolt", None) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_since(w) > 1.0 && case_choose(w, "Where were you", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r52_05_where"),
            when: |w| case_before(w) || case_heard(w, "And it's like them"),
            camera: standing_view,
            layout: story_layout,
        },
        // "You couldn't have known a face from there": the check counts the 31 m and the dark.
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || case_choose(w, "You couldn't have known", None)
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r52_06_doubt"),
            when: |w| case_before(w) || case_options(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || case_choose(w, "From that far off", Some(true))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r52_07_wont_swear"),
            when: |w| case_before(w) || case_heard(w, "Tell the watch what you like"),
            camera: standing_view,
            layout: story_layout,
        },
        // The watchman: nobody swears to it now, so Pip goes home.
        LiveMoment {
            name: "",
            when: |w| case_talk(w, "Watchman Aldo"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("", "r52b_08_the_watch"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || case_choose(w, "Pip didn't do it", None) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r52_08_let_go"),
            when: |w| case_before(w) || case_heard(w, "Then they go home"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r52_09_out"),
            when: |w| {
                case_before(w) || {
                    let _ = call_api(w, "story.stop", json!({}));
                    case_show(w, Some("case"))
                }
            },
            camera: case_lockup_view,
            layout: story_layout,
        },
        // Behind Ilse's stall: the flour on the board, the print in the mud.
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || {
                    fence_put_player(w, CASE_STALL_FEET, LAW_STALL);
                    case_show(w, Some("case"))
                }
            },
            camera: case_stall_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r52_10_the_stall"),
            when: |w| case_before(w) || case_since(w) > 1.5,
            camera: case_stall_view,
            layout: story_layout,
        },
        // Edda: the flour puts it to her, and she owns up.
        LiveMoment {
            name: "",
            when: |w| case_before(w) || case_talk(w, "Edda"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_since(w) > 2.0 && case_choose(w, "There was flour", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_since(w) > 1.0 && case_choose(w, "And a woman's shoe", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r52_11_edda"),
            when: |w| case_before(w) || case_heard(w, "I meant to sell it"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || case_choose(w, "Tell the watch yourself", None)
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_said(w, "... All right.") && case_since(w) > 1.5)
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // What the story keeps: the case, and the quest.
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || {
                    let _ = call_api(w, "story.stop", json!({}));
                    case_show(w, Some("case"))
                }
            },
            camera: law_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r52_12_the_case"),
            when: |w| case_before(w) || case_since(w) > 1.5,
            camera: law_cell_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------- round 53: word gets round

/// The West End's folk for the word shots, in the law shots' yard: name, talk tag, household
/// (the story's stand-in for NPC AI's residents' homes), colour and feet (x, z). Round the
/// stall (the green), out by the watch post (the lane: more than talking distance from the
/// green, so the word has to be carried there; Ama Brisk stands between), the Brand house in
/// the yard's far corner, the reeve by the guard room.
pub(super) const WORD_FOLK: [(&str, &str, &str, u32, [f64; 2]); 12] = [
    (
        "Gerda Lowe",
        "laundress",
        "westend.lowe",
        0xc9b28a,
        [-0.5, 2.6],
    ),
    (
        "Hild Saddler",
        "greengrocer",
        "westend.saddler",
        0x7aa05a,
        [1.5, 3.4],
    ),
    (
        "Merrit Penn",
        "cloth_merchant",
        "westend.penn",
        0x8a5a9a,
        [2.9, 2.0],
    ),
    (
        "Ama Brisk",
        "baker_stall",
        "westend.brisk",
        0xd09a5a,
        [6.2, 4.6],
    ),
    (
        "Rolf Brisk",
        "baker",
        "westend.brisk",
        0xb07a4a,
        [10.0, 7.6],
    ),
    (
        "Cobb Marsh",
        "field_hand",
        "westend.marsh",
        0x6a7a4a,
        [11.2, 9.2],
    ),
    (
        "Orm Saddler",
        "gardener",
        "westend.saddler",
        0x5a8a6a,
        [11.6, 4.4],
    ),
    ("Una Vell", "healer", "westend.vell", 0x9ab0c0, [9.2, 9.9]),
    (
        "Aldous Penn",
        "reeve",
        "westend.penn",
        0x3a4a7a,
        [-1.4, -0.9],
    ),
    (
        "Harl Brand",
        "watch",
        "westend.brand",
        0x5a5a6a,
        [-4.4, 8.6],
    ),
    (
        "Edda Brand",
        "night_watch",
        "westend.brand",
        0x7a6a8a,
        [-3.3, 9.1],
    ),
    ("Corwen", "fiddler", "westend.brand", 0xc87a3a, [-4.8, 7.5]),
];
/// Where the player stands at the start: out of the way, within earshot of the green, the
/// lane and the Brand house.
pub(super) const WORD_PLAYER: DVec3 = DVec3::new(4.6, 0.6, 11.0);

/// The word shots' state: when the story last passed a quarter hour (law clock seconds), how
/// many it has passed, and the chain the player walks back ("Who told you that?").
#[derive(Resource, Default)]
pub(super) struct WordShot {
    pub(super) passed: Option<f64>,
    pub(super) passes: usize,
    pub(super) chain: Vec<String>,
    /// The telling the last moment waited for (the camera frames its teller and hearer).
    pub(super) focus: Value,
}

/// `editor --headless --size 2560x1440 --shots <dir> --script word`: round 53, word gets
/// round, in the law shots' yard on market day, the West End's folk standing about it (the
/// green by the stall, the lane by the watch post, the Brand house in the far corner; their
/// households given to the story as NPC AI's residents would give them). What They Say starts
/// (outright: the shot has no Valley opening): Gerda Lowe puts it about that Corwen sells tin
/// for copper. A quarter hour at a time the word goes round, said aloud over each teller
/// within the player's earshot, and changes as it goes (the when dropped, three pots grown to
/// five, the core "is a cheat"); once five of good report say it, it is common fame and Corwen
/// is held in the lockup. The player asks who told whom back to Gerda, sets one hearer right
/// (the check forced to pass, SHOT-ONLY: the editor has no RPG skills), and shows the reeve it
/// came from spite: Corwen goes home. Then the What they say panel. `word_before`: the same
/// yard and folk with the story as it was before this round: nobody says anything.
pub fn word_shots(dir: String, before: bool) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, false, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 14.0;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        standing_stand_in_rpg(world);
        fence_put_player(world, WORD_PLAYER, LAW_STALL);
        let _ = call_api(world, "story.quests", json!({}));
        for (name, _, home, _, _) in WORD_FOLK {
            let _ = call_api(
                world,
                "story.rumour",
                json!({"act": "home", "who": name, "home": home}),
            );
        }
        let _ = call_api(world, "story.quests", json!({"start": "what_they_say"}));
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(WordShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: (!before).then_some("rumour"),
            ..Default::default()
        });
    };
    let director = std::sync::Arc::new(live_director_at(
        dir.clone(),
        word_moments(before),
        "conversation",
    ));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(
            DVec3::new(4.5, 2.6, 10.0),
            LAW_STALL + DVec3::new(1.0, 0.8, 3.0),
        ),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..3600 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The law shots' villagers go (the watchman stays); the West End's folk stand about the yard.
pub(super) fn word_folk(world: &mut World, editor: &mut Editor) {
    let gone: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| {
            LAW_FOLK
                .iter()
                .any(|f| f.0 != "Watchman Aldo" && n.as_str().starts_with(f.0))
        })
        .map(|(e, _)| e)
        .collect();
    for e in gone {
        if let Ok(ent) = world.get_entity_mut(e) {
            ent.despawn();
        }
    }
    for (name, tag, _, hex, at) in WORD_FOLK {
        let feet = DVec3::new(at[0], 0.0, at[1]);
        // Each faces the middle of their own knot: the green, the lane, the Brand house.
        let mid = if at[0] > 6.0 {
            [10.4, 7.6]
        } else if at[0] < -2.5 {
            [-4.2, 8.4]
        } else {
            [1.6, 2.4]
        };
        let face = DVec3::new(mid[0] - at[0], 0.0, mid[1] - at[1]);
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32)),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
}

pub(super) fn word_sky(world: &mut World, hour: f64) {
    let sky = world
        .resource::<TypeRegistry>()
        .resource("Sky")
        .map(|r| r.patch);
    if let Some(patch) = sky {
        let _ = patch(
            world,
            json!({"hour": hour, "day_of_year": 80.0, "hours_per_second": 0.0}),
        );
    }
}

/// The story's words going round (story.rumour's state; null before this round).
pub(super) fn word_state(world: &mut World) -> Value {
    call_api(world, "story.rumour", json!({})).unwrap_or_default()
}

/// What They Say's word.
pub(super) fn word_tin(world: &mut World) -> Value {
    word_state(world)["rumours"]
        .as_array()
        .and_then(|a| a.iter().rev().find(|r| r["id"] == "corwen_tin").cloned())
        .unwrap_or_default()
}

/// Waits a quarter hour of game time at a time (every 1.4 s, the sky following) until `cond`
/// holds of the words' state and one of the tellings in the last quarter hour (or of the
/// state alone: the telling Null), then gives the telling's words over the teller a moment.
/// At most 40 quarter hours in all (ten hours: the noon court is a day off).
pub(super) fn word_until(world: &mut World, cond: fn(&Value, &Value) -> bool) -> bool {
    if case_before(world) {
        return true;
    }
    let now = law_now(world);
    let (passed, passes) = {
        let s = world.resource::<WordShot>();
        (s.passed, s.passes)
    };
    let since = passed.map_or(f64::MAX, |p| now - p);
    if (0.6..1.4).contains(&since) {
        let st = word_state(world);
        let last = word_newest(&st)["at_h"].as_f64();
        let mut tellings: Vec<Value> = st["told"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|t| last.is_some() && t["at_h"].as_f64() == last && t["right"] != true)
            .cloned()
            .collect();
        tellings.push(Value::Null);
        if let Some(t) = tellings.into_iter().find(|t| cond(&st, t)) {
            world.resource_mut::<WordShot>().focus = t;
            return true;
        }
    }
    if passes >= 40 {
        return true;
    }
    if since >= 1.4 {
        let _ = call_api(world, "story.rumour", json!({"act": "pass", "hours": 0.25}));
        let h = world
            .get_resource::<engine::world::GameClock>()
            .map_or(14.0, |c| c.hour());
        word_sky(world, h + 0.25);
        let mut s = world.resource_mut::<WordShot>();
        s.passed = Some(now);
        s.passes += 1;
    }
    false
}

/// The newest telling (in the last quarter hour passed).
pub(super) fn word_newest(st: &Value) -> Value {
    st["told"]
        .as_array()
        .and_then(|t| t.first().cloned())
        .unwrap_or_default()
}

/// A telling of the word to one who hadn't heard it (not a setting right).
pub(super) fn word_telling(t: &Value) -> bool {
    !t["text"].as_str().unwrap_or_default().is_empty() && t["right"] != true
}

/// The teller and the hearer of the newest telling, side on, its words over the teller.
pub(super) fn word_told_view(world: &mut World) -> (DVec3, DVec3) {
    let focus = world.resource::<WordShot>().focus.clone();
    let t = if focus.is_null() {
        word_newest(&word_state(world))
    } else {
        focus
    };
    let at = |world: &mut World, n: &Value| {
        named_entity(world, n.as_str().unwrap_or_default())
            .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
    };
    let (Some(p), Some(q)) = (at(world, &t["teller"]), at(world, &t["hearer"])) else {
        return word_green_view(world);
    };
    let (from, look) = side_on(p, q, LAW_SHRINE);
    let back = (from - look).normalize_or_zero();
    (from + back * 2.6 + DVec3::Y * 0.6, look + DVec3::Y * 0.5)
}

/// The yard from its open side: the green, the lane and the Brand house.
pub(super) fn word_green_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(6.5, 4.6, 15.0), DVec3::new(2.5, 0.6, 4.5))
}

/// The shared talk with `who` (the player before them), the Story tab on word.yarn.
pub(super) fn word_talk(world: &mut World, who: &str) -> bool {
    if !standing_talk(world, who) {
        return false;
    }
    if !case_before(world) {
        crate::story::open(world, "dialogue/shared/word.yarn");
    }
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Corwen through the cell's bars (before this round: wherever he stands).
pub(super) fn word_talk_to_corwen(world: &mut World) -> bool {
    let Some(e) = named_entity(world, "Corwen") else {
        return false;
    };
    let at = world
        .get::<Transform>(e)
        .map(|t| t.translation)
        .unwrap_or(LAW_CELL);
    if case_before(world) || at.distance(LAW_CELL) > 2.5 {
        return word_talk(world, "Corwen");
    }
    fence_put_player(world, CASE_AT_BARS, at);
    fence_talk(world, "Corwen", "dialogue/shared/word.yarn");
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

pub(super) fn word_corwen_view(world: &mut World) -> (DVec3, DVec3) {
    let at = named_entity(world, "Corwen")
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(LAW_CELL);
    if at.distance(LAW_CELL) > 2.5 {
        standing_view(world)
    } else {
        law_cell_view(world)
    }
}

/// The chain the player walks back: one who heard it two tellings from the source (else the
/// furthest), the one who told them, and the one who told that one.
pub(super) fn word_pick_chain(world: &mut World) -> bool {
    let w = word_tin(world);
    let heard: Vec<Value> = w["heard"].as_array().cloned().unwrap_or_default();
    let via_of = |who: &str| -> String {
        heard
            .iter()
            .find(|h| h["who"] == who)
            .and_then(|h| h["via"].as_str())
            .unwrap_or_default()
            .to_string()
    };
    let hops = |who: &str| {
        let mut n = 0;
        let mut at = who.to_string();
        while n < 12 {
            let v = via_of(&at);
            if v.is_empty() || v == "talk" || v == "player" {
                break;
            }
            at = v;
            n += 1;
        }
        n
    };
    let ok = |h: &Value| {
        let who = h["who"].as_str().unwrap_or_default();
        who != "player"
            && h["right"] != true
            && h["spite"].as_str().unwrap_or_default().is_empty()
            && who != "Watchman Aldo"
    };
    let start = heard
        .iter()
        .filter(|h| ok(h))
        .map(|h| h["who"].as_str().unwrap_or_default().to_string())
        .find(|w| hops(w) == 2)
        .or_else(|| {
            heard
                .iter()
                .filter(|h| ok(h))
                .map(|h| h["who"].as_str().unwrap_or_default().to_string())
                .max_by_key(|w| hops(w))
        })
        .unwrap_or_else(|| "Ama Brisk".to_string());
    let mut chain = vec![start.clone()];
    let mut at = start;
    while chain.len() < 3 {
        let v = via_of(&at);
        if v.is_empty() || v == "talk" || v == "player" {
            break;
        }
        chain.push(v.clone());
        at = v;
    }
    world.resource_mut::<WordShot>().chain = chain;
    true
}

pub(super) fn word_chain(world: &World, k: usize) -> String {
    world
        .get_resource::<WordShot>()
        .and_then(|s| s.chain.get(k).cloned())
        .unwrap_or_default()
}

/// One who heard it far from the source, not on the chain walked, to set right.
pub(super) fn word_far_one(world: &mut World) -> String {
    let chain = world.resource::<WordShot>().chain.clone();
    let w = word_tin(world);
    w["heard"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|h| {
            let who = h["who"].as_str().unwrap_or_default();
            who != "player"
                && who != "Watchman Aldo"
                && who != "Aldous Penn"
                && !chain.iter().any(|c| c == who)
                && h["right"] != true
                && h["spite"].as_str().unwrap_or_default().is_empty()
                && !["", "talk", "player", "Gerda Lowe"].contains(&h["via"].as_str().unwrap_or(""))
        })
        .map(|h| h["who"].as_str().unwrap_or_default().to_string())
        .next()
        .unwrap_or_else(|| "Una Vell".to_string())
}

/// Talks with the `k`th of the chain (if there is one), and asks what they've heard.
pub(super) fn word_ask(world: &mut World, k: usize) -> bool {
    let who = word_chain(world, k);
    if who.is_empty() {
        return true;
    }
    word_talk(world, &who)
}

/// The word shots' moments (round 53).
pub(super) fn word_moments(before: bool) -> Vec<LiveMoment> {
    let shot = |after: &'static str, b: &'static str| if before { b } else { after };
    let only_after = |after: &'static str| if before { "" } else { after };
    vec![
        // Gerda puts it about on the green, said aloud.
        LiveMoment {
            name: shot("r53_00_gerda_puts_it_about", "r53b_00_the_yard"),
            when: |w| {
                law_clock(w) > 3.0
                    && word_until(w, |_, t| word_telling(t) && t["teller"] == "Gerda Lowe")
            },
            camera: |w| {
                if case_before(w) {
                    word_green_view(w)
                } else {
                    word_told_view(w)
                }
            },
            layout: story_layout,
        },
        // Passed on, and grown.
        LiveMoment {
            name: only_after("r53_01_grown_in_the_telling"),
            when: |w| {
                word_until(w, |_, t| {
                    word_telling(t) && t["sharpened"] == true && t["teller"] != "Gerda Lowe"
                })
            },
            camera: word_told_view,
            layout: story_layout,
        },
        // Down to its core, along the lane.
        LiveMoment {
            name: only_after("r53_02_down_to_the_core"),
            when: |w| {
                word_until(w, |_, t| {
                    word_telling(t)
                        && t["levelled"] == true
                        && !t["text"].as_str().unwrap_or_default().contains("pots")
                })
            },
            camera: word_told_view,
            layout: story_layout,
        },
        // Common fame: Corwen held for the noon court.
        LiveMoment {
            name: "",
            when: |w| {
                word_until(w, |st, _| {
                    st["rumours"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|r| r["fame"] == "Corwen"))
                }) && case_show(w, Some("rumour"))
            },
            camera: word_corwen_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_03_common_fame"),
            when: |w| case_since(w) > 1.5,
            camera: word_corwen_view,
            layout: story_layout,
        },
        // Corwen, through the bars.
        LiveMoment {
            name: "",
            when: word_talk_to_corwen,
            camera: word_corwen_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("r53_04_corwen", "r53b_04_corwen"),
            when: standing_greeted,
            camera: word_corwen_view,
            layout: story_layout,
        },
        // Who told whom: the chain walked back.
        LiveMoment {
            name: "",
            when: |w| word_pick_chain(w) && word_ask(w, 0),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("", "r53b_05_nothing_heard"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || case_choose(w, "Heard anything?", None) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_05_heard_anything"),
            when: |w| case_before(w) || case_options(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || case_choose(w, "Who told you that?", None) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_06_who_told_you"),
            when: |w| case_before(w) || case_heard(w, ""),
            camera: standing_view,
            layout: story_layout,
        },
        // The one who told them.
        LiveMoment {
            name: "",
            when: |w| case_before(w) || word_ask(w, 1),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_since(w) > 2.0 && case_choose(w, "Heard anything?", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_since(w) > 1.0 && case_choose(w, "Who told you that?", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_07_and_who_told_them"),
            when: |w| case_before(w) || case_heard(w, ""),
            camera: standing_view,
            layout: story_layout,
        },
        // Gerda: nobody told her.
        LiveMoment {
            name: "",
            when: |w| case_before(w) || word_ask(w, 2),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_since(w) > 2.0 && case_choose(w, "Heard anything?", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_since(w) > 1.0 && case_choose(w, "Who told you that?", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_08_nobody_told_me"),
            when: |w| case_before(w) || case_heard(w, "And I'll say it"),
            camera: standing_view,
            layout: story_layout,
        },
        // One far down the chain set right: the check counts how far, and the spite behind.
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || {
                    let who = word_far_one(w);
                    word_talk(w, &who)
                }
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_since(w) > 2.0 && case_choose(w, "Heard anything?", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_09_thats_not_how_it_was"),
            when: |w| case_before(w) || case_options(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || case_choose(w, "That's not how it was.", Some(true))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_10_set_right"),
            when: |w| case_before(w) || case_heard(w, "Isn't it?"),
            camera: standing_view,
            layout: story_layout,
        },
        // The reeve: it came from spite.
        LiveMoment {
            name: "",
            when: |w| word_talk(w, "Aldous Penn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: shot("", "r53b_11_the_reeve"),
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w)
                    || (case_since(w) > 2.0 && case_choose(w, "About what they're saying", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_11_the_reeve"),
            when: |w| case_before(w) || case_options(w),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || case_choose(w, "It started with", None) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_12_spite_is_it"),
            when: |w| case_before(w) || case_heard(w, "Spite, is it"),
            camera: standing_view,
            layout: story_layout,
        },
        // Corwen out, and what the story keeps.
        LiveMoment {
            name: "",
            when: |w| {
                case_before(w) || {
                    let _ = call_api(w, "story.stop", json!({}));
                    case_show(w, Some("rumour"))
                }
            },
            camera: case_lockup_view,
            layout: story_layout,
        },
        LiveMoment {
            name: only_after("r53_13_let_go"),
            when: |w| case_before(w) || case_since(w) > 1.5,
            camera: case_lockup_view,
            layout: story_layout,
        },
    ]
}

/// Hob Garrow, the follower the companions' shots hire (by the yard's gate, off the green).
pub(super) const PURGE_HOB: DVec3 = DVec3::new(7.6, 0.0, 10.4);
/// Where the purgation and the penance are held in the yard: before the sanctuary shrine
/// (SHOT-ONLY: the Valley's shrine on the green stands where the RPG builds the West End).
pub(super) const PURGE_AT: DVec3 = DVec3::new(4.0, 0.0, -2.2);

/// The purge shots' state: when the oath's morning came, and whether the four were asked.
#[derive(Resource, Default)]
pub(super) struct PurgeShot {
    pub(super) morning: Option<f64>,
    pub(super) asked: bool,
    pub(super) passes: usize,
}

/// The RPG's party as the story asks for it (rpg.hire_terms, recruit, party, approve,
/// pay_wage, dismiss), SHOT-ONLY: the editor has no RPG. Hob Garrow asks 10 chits a day, likes
/// drink and minds deceit; each change is told as the RPG tells it (companion_joins, approval,
/// companion_parts).
#[derive(Resource, Clone, Default)]
pub(super) struct PartyStandIn(Value);

pub(super) fn purge_stand_in_party(world: &mut World) {
    world.insert_resource(PartyStandIn(json!({"members": [], "chits": 60, "paid": 0})));
    fn who(w: &mut World, args: &Value) -> Result<(Entity, String), String> {
        let e = match &args["who"] {
            Value::Number(n) => Entity::from_bits(n.as_u64().unwrap_or(0)),
            Value::String(s) => named_entity(w, s).ok_or("nobody")?,
            _ => return Err("who?".into()),
        };
        let name = w
            .get::<Name>(e)
            .map(|n| n.as_str().to_string())
            .unwrap_or_default();
        Ok((e, name))
    }
    fn told(w: &mut World, kind: &str, target: Entity, item: &str, n: f64) {
        let me = engine_script::quest_world::player(w);
        w.write_message(engine::world::StoryEvent {
            kind: kind.into(),
            actor: me,
            target: Some(target),
            item: item.into(),
            place: String::new(),
            amount: n,
        });
    }
    fn tier(a: i64) -> &'static str {
        match a {
            a if a < -20 => "Wary",
            a if a < 25 => "Neutral",
            a if a < 50 => "Friendly",
            a if a < 80 => "Loyal",
            _ => "Devoted",
        }
    }
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.hire_terms", "SHOT-ONLY stand-in", "{}", |w, args| {
        let (_, name) = who(w, &args)?;
        if name != "Hob Garrow" {
            return Ok(json!({"can": false, "why": "They won't travel with you."}));
        }
        let p = w.resource::<PartyStandIn>().0.clone();
        let members = p["members"].as_array().cloned().unwrap_or_default();
        let in_party = members.iter().any(|m| m["name"] == name);
        let room = if members.is_empty() { 1 } else { 0 };
        let can = !in_party && room > 0 && p["chits"].as_u64().unwrap_or(0) >= 10;
        Ok(
            json!({"kind": "follower", "wage": 10, "style": "tank", "in_party": in_party,
                  "room_left": room, "can": can, "why": ""}),
        )
    });
    apis.register("rpg.recruit", "SHOT-ONLY stand-in", "{}", |w, args| {
        let (e, name) = who(w, &args)?;
        let days = args["days"].as_u64().unwrap_or(1);
        {
            let p = &mut w.resource_mut::<PartyStandIn>().0;
            let have = p["chits"].as_u64().unwrap_or(0);
            if have < 10 * days {
                return Err(format!(
                    "They ask {} chits, and you have {have}.",
                    10 * days
                ));
            }
            p["chits"] = json!(have - 10 * days);
            if let Some(m) = p["members"].as_array_mut() {
                m.push(
                    json!({"name": name, "kind": "follower", "wage": 10, "approval": 0,
                              "tier": "Neutral", "days_paid": days as f64, "due": false}),
                );
            }
        }
        told(w, "companion_joins", e, "", days as f64);
        Ok(json!({"ok": true, "name": name}))
    });
    apis.register("rpg.party", "SHOT-ONLY stand-in", "{}", |w, _| {
        let p = w.resource::<PartyStandIn>().0.clone();
        Ok(json!({"members": p["members"], "room": 1}))
    });
    apis.register("rpg.approve", "SHOT-ONLY stand-in", "{}", |w, args| {
        let (e, name) = who(w, &args)?;
        let deed = args["deed"].as_str().unwrap_or("story").to_string();
        let delta = args["delta"].as_i64().unwrap_or(match deed.as_str() {
            "deceit" => -6,
            "drink" => 4,
            _ => 0,
        });
        {
            let p = &mut w.resource_mut::<PartyStandIn>().0;
            let Some(m) = p["members"]
                .as_array_mut()
                .and_then(|ms| ms.iter_mut().find(|m| m["name"] == name))
            else {
                return Err("They aren't with you.".into());
            };
            let a = (m["approval"].as_i64().unwrap_or(0) + delta).clamp(-100, 100);
            m["approval"] = json!(a);
            m["tier"] = json!(tier(a));
        }
        if delta != 0 {
            told(w, "approval", e, &deed, delta as f64);
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.pay_wage", "SHOT-ONLY stand-in", "{}", |_, args| {
        Ok(json!({"ok": true, "chits": 10 * args["days"].as_u64().unwrap_or(1)}))
    });
    apis.register("rpg.dismiss", "SHOT-ONLY stand-in", "{}", |w, args| {
        let (e, name) = who(w, &args)?;
        if let Some(m) = w.resource_mut::<PartyStandIn>().0["members"].as_array_mut() {
            m.retain(|m| m["name"] != name);
        }
        told(w, "companion_parts", e, "dismissed", 0.0);
        Ok(json!({"ok": true}))
    });
}

/// `editor --headless --size 2560x1440 --shots <dir> --script purge`: round 54, clearing a
/// name, in the word shots' yard and folk. What They Say has gone round (four hours passed at
/// once) and Corwen is held on common fame, put to purgation: his oath and four neighbours of
/// good report who swear with him, before the shrine at ten the next morning, before the
/// noon court. The reeve says how; Edda (his own house), Rolf (a grudge) and Hild (she
/// believes it) won't; Hild set right (the check forced to pass, SHOT-ONLY) will. Three more
/// are asked through the story's API (SHOT-ONLY, as the talk asks). Next morning the four are
/// sent to the shrine (NPC AI's errands), the oaths are said over their heads, and the reeve
/// lets Corwen go. Gerda, traced as the source (SHOT-ONLY: through the API, as the R53 shots
/// walk it), is put to penance and unsays it there the morning after. Then Hob Garrow is hired
/// for three days' wage (the RPG's party stood in, SHOT-ONLY), and minds a lie told in front
/// of him. `purge_before`: the same yard with the story as it was: the reeve has nothing to
/// offer, Hob nothing to ask, and the noon court pillories Corwen.
pub fn purge_shots(dir: String, before: bool) -> ShotScript {
    let moments = if before {
        purge_before_moments()
    } else {
        purge_moments()
    };
    purge_shots_of(dir, before, moments)
}

/// Only Hob Garrow's part of the purgation shots (hired, minding a lie): a quick look at the
/// companions' talk and panel.
pub fn purge_hob_shots(dir: String) -> ShotScript {
    let mut moments = purge_moments();
    let at = moments
        .iter()
        .position(|m| m.name == "r54_15_hob")
        .map_or(0, |i| i.saturating_sub(1));
    let hob = moments.split_off(at);
    purge_shots_of(dir, false, hob)
}

pub(super) fn purge_shots_of(dir: String, before: bool, moments: Vec<LiveMoment>) -> ShotScript {
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, true, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            // Hob Garrow, by the gate.
            let face = LAW_STALL - PURGE_HOB;
            let e = editor::spawn_with(
                world,
                editor,
                "Hob Garrow".into(),
                vec![("Talk", json!({"tags": ["watch_off_duty"]}))],
                Transform::from_translation(PURGE_HOB)
                    .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32)),
            );
            world.spawn((
                Name::new("Hob Garrow (stand-in body)"),
                Transform::from_xyz(0.0, 0.6, 0.0),
                MeshRenderer::new(
                    Shape::Capsule {
                        radius: 0.3,
                        height: 1.2,
                        segments: 0,
                    },
                    StandardMaterial::hex(0x4a5a7a),
                ),
                ChildOf(e),
            ));
            // A lie for the party to see (SHOT-ONLY talk).
            let _ = std::fs::create_dir_all(root.join("dialogue"));
            let _ = std::fs::write(
                root.join("dialogue/shot_lie.yarn"),
                "title: Lie\n---\n_: You weren't at the shrine this morning.\n\
                 -> I was. At the back, praying. #check:lie:6\n    _: Were you, now.\n===\n",
            );
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 6.5;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        standing_stand_in_rpg(world);
        purge_stand_in_party(world);
        fence_put_player(world, WORD_PLAYER, LAW_STALL);
        let _ = call_api(world, "story.quests", json!({}));
        for (name, _, home, _, _) in WORD_FOLK {
            let _ = call_api(
                world,
                "story.rumour",
                json!({"act": "home", "who": name, "home": home}),
            );
        }
        let _ = call_api(world, "story.quests", json!({"start": "what_they_say"}));
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(PurgeShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: Some(if before { "rumour" } else { "purge" }),
            ..Default::default()
        });
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(
            DVec3::new(4.5, 2.6, 10.0),
            LAW_STALL + DVec3::new(1.0, 0.8, 3.0),
        ),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..4200 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// Passes `hours` of game time (the words going round as it passes), the sky following.
pub(super) fn purge_pass(world: &mut World, hours: f64) {
    let _ = call_api(
        world,
        "story.rumour",
        json!({"act": "pass", "hours": hours}),
    );
    let h = world
        .get_resource::<engine::world::GameClock>()
        .map_or(10.0, |c| c.hour());
    word_sky(world, h + hours);
}

/// On to the next `hour` o'clock.
pub(super) fn purge_pass_to(world: &mut World, hour: f64) {
    let h = world
        .get_resource::<engine::world::GameClock>()
        .map_or(10.0, |c| c.hour());
    purge_pass(world, (hour - h).rem_euclid(24.0));
}

/// The game's clock in hours since its first day (the story's hours: dues are counted on it).
pub(super) fn purge_clock(world: &World) -> f64 {
    world
        .get_resource::<engine::world::GameClock>()
        .map_or(0.0, |c| c.total_hours())
}

/// On to `due` on the game's clock, hours since its first day (nothing once it is there: a
/// moment asked again the next frame, the clock having jumped, waits no more).
pub(super) fn purge_pass_until(world: &mut World, due: f64) {
    let left = due - purge_clock(world);
    if left > 0.01 {
        purge_pass(world, left);
    }
}

/// When the reeve's court sits for Corwen, hours since the clock's first day.
pub(super) fn purge_court(world: &mut World) -> Option<f64> {
    call_api(world, "story.case", json!({}))
        .ok()
        .and_then(|s| s["cases"].as_array().cloned())
        .and_then(|cs| {
            cs.iter()
                .rev()
                .find(|c| c["named"] == "Corwen" && c["held"] == true)
                .and_then(|c| c["due_h"].as_f64())
        })
}

/// An hour at a time (a frame apart, the words going round) until common fame holds Corwen,
/// at most fourteen.
pub(super) fn purge_until_fame(world: &mut World) -> bool {
    let famous = word_tin(world)["fame"] == "Corwen";
    let passes = world.resource::<PurgeShot>().passes;
    if famous || passes >= 14 {
        return true;
    }
    purge_pass(world, 1.0);
    world.resource_mut::<PurgeShot>().passes += 1;
    false
}

/// The story's purgations and penances (null before this round).
pub(super) fn purge_state(world: &mut World) -> Value {
    call_api(world, "story.purge", json!({})).unwrap_or_default()
}

pub(super) fn purge_first(world: &mut World) -> Value {
    purge_state(world)["purges"][0].clone()
}

/// Whether a line starting `needle` is being said over someone's head now.
pub(super) fn purge_barked(world: &mut World, needle: &str) -> bool {
    call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["barks"].as_array().cloned())
        .is_some_and(|b| {
            b.iter()
                .any(|x| x["text"].as_str().is_some_and(|t| t.starts_with(needle)))
        })
}

/// The shared talk with `who`, the Story tab on purge.yarn (or companion.yarn) where their
/// topics are.
pub(super) fn purge_talk(world: &mut World, who: &str, file: &str) -> bool {
    if !standing_talk(world, who) {
        return false;
    }
    if !case_before(world) {
        crate::story::open(world, file);
    }
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The three more who will swear, asked through the story's API (SHOT-ONLY: as the talk asks
/// each), set right first where they believe it.
pub(super) fn purge_ask_the_rest(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    for who in ["Merrit Penn", "Cobb Marsh", "Una Vell", "Orm Saddler"] {
        let p = purge_first(world);
        let agreed = p["helpers"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|h| h["state"] == "agreed")
            .count();
        if agreed >= 4 {
            break;
        }
        let _ = call_api(world, "story.rumour", json!({"act": "right", "who": who}));
        let _ = call_api(world, "story.purge", json!({"act": "ask", "who": who}));
    }
    world.resource_mut::<PurgeShot>().asked = true;
    case_show(world, Some("purge"))
}

/// The morning of the oath: the purgation and the penance before the yard's shrine
/// (SHOT-ONLY), and on to half past nine (those who agreed are sent there).
pub(super) fn purge_morning(world: &mut World) -> bool {
    let at = PURGE_AT;
    let _ = call_api(
        world,
        "story.purge",
        json!({"act": "at", "word": "corwen_tin", "at": [at.x, at.y, at.z]}),
    );
    let _ = call_api(world, "story.stop", json!({}));
    // Gerda traced as the word's source while it is still said (SHOT-ONLY: as word.yarn's
    // "Who told you that?" walks it back), so she can be made to answer for it after.
    let _ = call_api(
        world,
        "story.rumour",
        json!({"act": "asked", "who": "Gerda Lowe"}),
    );
    // Half past nine on the morning of the oath (two hours before the court sits).
    let due = purge_first(world)["due_h"].as_f64();
    let court = purge_court(world);
    engine::core::log::info!(
        "purge shot: clock {:.2} h, oath due {due:?} h, court {court:?} h",
        purge_clock(world)
    );
    match due.or(court.map(|c| c - 2.0)) {
        Some(due) => purge_pass_until(world, due - 0.4),
        None => purge_pass_to(world, 9.6),
    }
    fence_put_player(world, PURGE_AT + DVec3::new(4.2, 0.6, 4.6), PURGE_AT);
    let now = law_now(world);
    world.resource_mut::<PurgeShot>().morning = Some(now);
    case_show(world, Some("purge"))
}

pub(super) fn purge_morning_since(world: &World) -> f64 {
    let now = law_now(world);
    now - world
        .get_resource::<PurgeShot>()
        .and_then(|s| s.morning)
        .unwrap_or(now)
}

/// Before the shrine, from the yard: the shrine, those gathered, the one swearing.
pub(super) fn purge_shrine_view(_: &mut World) -> (DVec3, DVec3) {
    (
        PURGE_AT + DVec3::new(3.6, 2.4, 6.4),
        PURGE_AT + DVec3::new(-0.2, 0.8, -0.6),
    )
}

/// Close on whoever is speaking over their head now (else the shrine).
pub(super) fn purge_bark_view(world: &mut World) -> (DVec3, DVec3) {
    let who = call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["barks"].as_array().and_then(|b| b.last().cloned()))
        .and_then(|b| b["speaker"].as_str().map(str::to_string))
        .unwrap_or_default();
    let Some(p) =
        named_entity(world, &who).and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
    else {
        return purge_shrine_view(world);
    };
    let toward = (DVec3::new(6.0, 0.0, 8.0) - p)
        .with_y(0.0)
        .normalize_or_zero();
    (
        p + toward * 4.6 + DVec3::new(0.8, 2.0, 0.0),
        p + DVec3::Y * 1.1,
    )
}

/// Hob Garrow and the player.
pub(super) fn purge_hob_view(world: &mut World) -> (DVec3, DVec3) {
    let p = named_entity(world, "Hob Garrow")
        .and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
        .unwrap_or(PURGE_HOB);
    (p + DVec3::new(-3.4, 2.0, 3.6), p + DVec3::Y * 1.0)
}

/// The round 54 moments.
pub(super) fn purge_moments() -> Vec<LiveMoment> {
    vec![
        // Held on common fame, put to purgation: the panel.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && purge_until_fame(w) && case_show(w, Some("purge")),
            camera: case_lockup_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_00_put_to_purgation",
            when: |w| case_since(w) > 3.0,
            camera: case_lockup_view,
            layout: story_layout,
        },
        // The reeve says how.
        LiveMoment {
            name: "",
            when: |w| purge_talk(w, "Aldous Penn", "dialogue/shared/purge.yarn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_01_the_reeve",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "About Corwen's purgation.", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: case_options,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Who can swear?", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_02_who_can_swear",
            when: |w| case_heard(w, "And nobody who believes"),
            camera: standing_view,
            layout: story_layout,
        },
        // His own house won't.
        LiveMoment {
            name: "",
            when: |w| purge_talk(w, "Edda Brand", "dialogue/shared/purge.yarn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 2.0 && case_choose(w, "Will you swear for Corwen?", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_03_his_own_house",
            when: |w| case_heard(w, "I'm of Corwen's own house"),
            camera: standing_view,
            layout: story_layout,
        },
        // A grudge won't.
        LiveMoment {
            name: "",
            when: |w| purge_talk(w, "Rolf Brisk", "dialogue/shared/purge.yarn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 2.0 && case_choose(w, "Will you swear for Corwen?", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_04_a_grudge",
            when: |w| case_heard(w, "Swear for Corwen, who"),
            camera: standing_view,
            layout: story_layout,
        },
        // Hild believes it; set right, she will.
        LiveMoment {
            name: "",
            when: |w| purge_talk(w, "Hild Saddler", "dialogue/shared/purge.yarn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 2.0 && case_choose(w, "Will you swear for Corwen?", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_05_she_believes_it",
            when: |w| case_heard(w, "I'll not swear to what I've heard"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Heard anything?", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 2.0 && case_choose(w, "That's not how it was.", Some(true)))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 3.0 && case_choose(w, "Will you swear for Corwen?", None))
                    || case_since(w) > 24.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_06_set_right_she_will",
            when: |w| case_heard(w, "I will.") || case_heard(w, "I'll swear."),
            camera: standing_view,
            layout: story_layout,
        },
        // Three more; who will and why the rest won't.
        LiveMoment {
            name: "",
            when: purge_ask_the_rest,
            camera: word_green_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_07_four_will_swear",
            when: |w| case_since(w) > 1.5,
            camera: word_green_view,
            layout: story_layout,
        },
        // Next morning, before the shrine.
        LiveMoment {
            name: "",
            when: purge_morning,
            camera: purge_shrine_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                if purge_morning_since(w) > 14.0
                    && purge_first(w)["state"] == "open"
                    && let Some(due) = purge_first(w)["due_h"].as_f64()
                {
                    purge_pass_until(w, due + 0.05);
                }
                purge_morning_since(w) > 15.0
            },
            camera: purge_shrine_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_08_corwens_oath",
            when: |w| purge_barked(w, "I did not do it") || purge_morning_since(w) > 80.0,
            camera: purge_shrine_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_09_they_swear",
            when: |w| {
                purge_barked(w, "I believe in my conscience")
                    || purge_barked(w, "I know Corwen")
                    || purge_morning_since(w) > 90.0
            },
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_10_that_is_purgation",
            when: |w| purge_barked(w, "With Corwen") || purge_morning_since(w) > 110.0,
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (purge_first(w)["state"] == "purged" && case_show(w, Some("purge")))
                    || purge_morning_since(w) > 120.0
            },
            camera: purge_shrine_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_11_purged",
            when: |w| case_since(w) > 1.5,
            camera: purge_shrine_view,
            layout: story_layout,
        },
        // Gerda answers for it.
        LiveMoment {
            name: "",
            when: |w| purge_talk(w, "Aldous Penn", "dialogue/shared/purge.yarn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 2.0
                    && case_choose(w, "Gerda Lowe should answer for what was said.", None))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_12_penance",
            when: |w| case_heard(w, "Gerda Lowe does penance"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                let _ = call_api(w, "story.stop", json!({}));
                // The penance before the yard's shrine too (SHOT-ONLY).
                let at = PURGE_AT;
                let _ = call_api(
                    w,
                    "story.purge",
                    json!({"act": "at", "word": "corwen_tin", "at": [at.x, at.y, at.z]}),
                );
                match purge_state(w)["penances"][0]["due_h"].as_f64() {
                    Some(due) => purge_pass_until(w, due - 0.4),
                    None => purge_pass_to(w, 8.6),
                }
                let now = law_now(w);
                w.resource_mut::<PurgeShot>().morning = Some(now);
                case_show(w, Some("purge"))
            },
            camera: purge_shrine_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                if purge_morning_since(w) > 12.0
                    && purge_state(w)["penances"][0]["state"] == "due"
                    && let Some(due) = purge_state(w)["penances"][0]["due_h"].as_f64()
                {
                    purge_pass_until(w, due + 0.05);
                }
                purge_morning_since(w) > 13.0
            },
            camera: purge_shrine_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_13_unsaid",
            when: |w| purge_barked(w, "I said Corwen") || purge_morning_since(w) > 70.0,
            camera: purge_bark_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_14_forgiven",
            when: |w| purge_barked(w, "Then it's unsaid") || purge_morning_since(w) > 80.0,
            camera: purge_bark_view,
            layout: story_layout,
        },
        // Hob Garrow, hired.
        LiveMoment {
            name: "",
            when: |w| purge_talk(w, "Hob Garrow", "dialogue/shared/companion.yarn"),
            camera: purge_hob_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_15_hob",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Would you travel with me?", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_16_his_terms",
            when: case_options,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_choose(w, "Come along. Three days, paid now.", None) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_said(w, "Then I'll get my things") && case_since(w) > 1.5)
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_17_hired",
            when: |w| {
                ((purge_barked(w, "Paid and packed") || purge_barked(w, "Right. I'll walk"))
                    || case_since(w) > 12.0)
                    && case_show(w, Some("companion"))
            },
            camera: purge_hob_view,
            layout: story_layout,
        },
        // A lie in front of him.
        LiveMoment {
            name: "",
            when: |w| {
                let _ = call_api(w, "story.stop", json!({}));
                if !standing_talk(w, "Merrit Penn") {
                    return false;
                }
                let _ = call_api(w, "story.stop", json!({}));
                let _ = call_api(
                    w,
                    "story.start",
                    json!({"path": "dialogue/shot_lie.yarn", "node": "Lie",
                           "owner": "Merrit Penn"}),
                );
                // Hob at the player's shoulder, as a follower walks.
                if let (Some(hob), Some(me)) = (named_entity(w, "Hob Garrow"), live_player_at(w)) {
                    let at = DVec3::new(me.x + 1.3, 0.0, me.z + 1.1);
                    engine_script::quest_world::put_feet(w, hob, at);
                }
                crate::story::open(w, "dialogue/shot_lie.yarn");
                case_mark(w)
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_since(w) > 2.0 && case_choose(w, "I was. At the back", Some(true)))
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54_18_he_minds_a_lie",
            when: |w| {
                ((purge_barked(w, "Lies come easy") || purge_barked(w, "Is that how you talk"))
                    || case_since(w) > 12.0)
                    && case_show(w, Some("companion"))
            },
            camera: purge_hob_view,
            layout: story_layout,
        },
    ]
}

/// The round 54 moments as the story was before it.
pub(super) fn purge_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && purge_until_fame(w) && case_show(w, Some("rumour")),
            camera: case_lockup_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54b_00_held",
            when: |w| case_since(w) > 3.0,
            camera: case_lockup_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| purge_talk(w, "Aldous Penn", "dialogue/shared/talk.yarn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54b_01_the_reeve",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| purge_talk(w, "Hob Garrow", "dialogue/shared/talk.yarn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54b_02_hob",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                let _ = call_api(w, "story.stop", json!({}));
                // Ten o'clock on the court's morning (the oath's hour after this round).
                let court = purge_court(w);
                engine::core::log::info!(
                    "purge before shot: clock {:.2} h, court {court:?} h",
                    purge_clock(w)
                );
                match court {
                    Some(c) => purge_pass_until(w, c - 1.95),
                    None => purge_pass_to(w, 10.05),
                }
                case_mark(w)
            },
            camera: purge_shrine_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54b_03_nobody_at_the_shrine",
            when: |w| case_since(w) > 4.0,
            camera: purge_shrine_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                match purge_court(w) {
                    Some(c) => purge_pass_until(w, c + 0.1),
                    None => purge_pass_to(w, 12.1),
                }
                case_show(w, Some("rumour"))
            },
            camera: case_lockup_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r54b_04_pilloried",
            when: |w| case_since(w) > 4.0,
            camera: case_lockup_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------------ round 55: on the road

/// The market square's signpost in the yard (SHOT-ONLY: the RPG puts its signposts in the
/// Valley), Ewan Dray's cart against the back wall, Kit Fenn of the Chartered Road by the
/// watch's post, Ostrow off the green, and the open ground past the courtyard's walls where the
/// road to Halfbell is waylaid.
pub(super) const ROAD_POST: DVec3 = DVec3::new(9.2, 0.0, 0.4);
pub(super) const ROAD_CART: DVec3 = DVec3::new(7.6, 0.0, -2.6);
pub(super) const ROAD_EWAN: DVec3 = DVec3::new(6.0, 0.0, -1.0);
pub(super) const ROAD_KIT: DVec3 = DVec3::new(10.6, 0.0, 2.6);
pub(super) const ROAD_OSTROW: DVec3 = DVec3::new(-2.4, 0.0, 5.4);
pub(super) const ROAD_AMBUSH: DVec3 = DVec3::new(15.0, 0.6, 12.5);
/// The RPG's waystations as the shots stand them in (id, name, region, road km).
pub(super) const ROAD_STATIONS: [(&str, &str, &str, f64); 6] = [
    ("westend", "the West End", "the Valley", 0.0),
    ("village", "the market square", "the Valley", 0.0),
    ("tavern", "the tavern", "the Valley", 0.0),
    ("farm", "the Ostrow farm", "the Valley", 1.8),
    ("halfbell", "Halfbell", "the Bell Road", 8.8),
    ("burnt_mill", "the Burnt Mill", "the Bell Foothills", 12.9),
];

/// The RPG's travel, homes and purse as the road's talk asks for them (rpg.waystations,
/// discover, travel, ambush, pay, give, buy_home), SHOT-ONLY: the editor has no RPG. The player
/// knows the Valley's four waystations; a trip whose road a story's ambush waits on (or one
/// forced) is waylaid on the open ground past the walls, two highwaymen in the way.
#[derive(Resource, Clone, Default)]
pub(super) struct RoadStandIn(Value);

/// The road shots' state.
#[derive(Resource, Default)]
pub(super) struct RoadShot {
    /// When the cart's hour came (law clock seconds).
    pub(super) waylaid: Option<f64>,
}

pub(super) fn road_here(world: &mut World) -> Option<&'static str> {
    let at = live_player_at(world)?;
    (DVec3::new(at.x - ROAD_POST.x, 0.0, at.z - ROAD_POST.z).length() <= 12.0).then_some("village")
}

/// Two highwaymen on the road, facing the player (stand-in bodies, SHOT-ONLY: the RPG's
/// waylaying spawns NPC AI's).
pub(super) fn road_highwaymen(world: &mut World) {
    if named_entity(world, "Highwayman 1").is_some() {
        return;
    }
    for (i, off) in [DVec3::new(1.2, 0.0, 2.2), DVec3::new(-1.6, 0.0, 2.6)]
        .into_iter()
        .enumerate()
    {
        let feet = DVec3::new(ROAD_AMBUSH.x, 0.0, ROAD_AMBUSH.z) + off;
        let face = DVec3::new(ROAD_AMBUSH.x - feet.x, 0.0, ROAD_AMBUSH.z - feet.z);
        let e = world
            .spawn((
                Name::new(format!("Highwayman {}", i + 1)),
                Transform::from_translation(feet)
                    .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32)),
                engine_script::quest_world::Talk::default(),
            ))
            .id();
        world.spawn((
            Name::new(format!("Highwayman {} (stand-in body)", i + 1)),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(if i == 0 { 0x5a2a2a } else { 0x4a3a2a }),
            ),
            ChildOf(e),
        ));
    }
}

pub(super) fn road_stand_in_rpg(world: &mut World) {
    world.insert_resource(RoadStandIn(json!({
        "known": ["westend", "village", "tavern", "farm"], "ambush": null, "trips": [],
        "paid": [], "given": 0
    })));
    fn tell(w: &mut World, kind: &str, item: &str, place: &str) {
        let me = engine_script::quest_world::player(w);
        w.write_message(engine::world::StoryEvent {
            kind: kind.into(),
            actor: me,
            target: me,
            item: item.into(),
            place: place.into(),
            amount: 1.0,
        });
    }
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.waystations", "SHOT-ONLY stand-in", "{}", |w, _| {
        let here = road_here(w);
        let s = w.resource::<RoadStandIn>().0.clone();
        let list: Vec<Value> = ROAD_STATIONS
            .iter()
            .map(|(id, name, region, km)| {
                json!({"id": id, "name": name, "region": region, "road_km": km,
                       "known": s["known"].as_array().is_some_and(|k| k.iter().any(|x| x == id)),
                       "here": here == Some(*id)})
            })
            .collect();
        Ok(json!({"from": here, "waystations": list}))
    });
    apis.register("rpg.discover", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<RoadStandIn>();
        let id = args["id"].clone();
        let known = s.0["known"].as_array_mut().ok_or("known")?;
        let new = !known.contains(&id);
        if new {
            known.push(id);
        }
        Ok(json!({"ok": true, "new": new}))
    });
    apis.register("rpg.travel", "SHOT-ONLY stand-in", "{}", |w, args| {
        let to = args["to"].as_str().unwrap_or_default().to_string();
        let from = road_here(w).ok_or("Find a signpost to set out from.")?;
        let force = {
            let mut s = w.resource_mut::<RoadStandIn>();
            s.0["trips"]
                .as_array_mut()
                .ok_or("trips")?
                .push(args.clone());
            if s.0["ambush"]["to"] == to {
                let k = s.0["ambush"]["kind"].as_str().map(str::to_string);
                s.0["ambush"] = Value::Null;
                k
            } else {
                args["waylaid"].as_str().map(str::to_string)
            }
        };
        tell(w, "travel", "", &to);
        if let Some(k) = &force {
            road_highwaymen(w);
            fence_put_player(w, ROAD_AMBUSH, ROAD_AMBUSH + DVec3::new(0.0, 0.0, 2.4));
            tell(w, "waylaid", k, &to);
        }
        Ok(json!({"from": from, "to": to, "waylaid": force}))
    });
    apis.register("rpg.ambush", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<RoadStandIn>();
        if args["clear"] == true {
            s.0["ambush"] = Value::Null;
        } else if args["to"].is_string() {
            s.0["ambush"] = json!({"to": args["to"], "kind": args["kind"]});
        }
        Ok(json!({"armed": !s.0["ambush"].is_null(), "to": s.0["ambush"]["to"]}))
    });
    apis.register("rpg.pay", "SHOT-ONLY stand-in", "{}", |w, args| {
        if let Some(p) = w.resource_mut::<RoadStandIn>().0["paid"].as_array_mut() {
            p.push(args.clone());
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.give", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<RoadStandIn>();
        if args["item"] == "chit" {
            let n = s.0["given"].as_u64().unwrap_or(0) + args["count"].as_u64().unwrap_or(1);
            s.0["given"] = json!(n);
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.buy_home", "SHOT-ONLY stand-in", "{}", |w, args| {
        let home = args["home"].as_str().unwrap_or_default().to_string();
        let _ = call_api(
            w,
            "story.facts",
            json!({"set": {format!("home_{home}"): 1}}),
        );
        Ok(json!({"ok": true}))
    });
}

/// The signpost, Ewan Dray's cart and the road's folk (stand-in bodies).
pub(super) fn road_props(world: &mut World, editor: &mut Editor) {
    use engine::render::MaterialPreset;
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    film_block(
        world,
        editor,
        "Signpost",
        ROAD_POST + DVec3::new(0.0, 1.2, 0.0),
        Vec3::new(0.14, 2.4, 0.14),
        0.0,
        preset(MaterialPreset::WoodPlanks),
    );
    for (i, (yaw, y)) in [(0.5f32, 2.1), (-0.9, 1.75)].into_iter().enumerate() {
        film_block(
            world,
            editor,
            &format!("Signpost arm {}", i + 1),
            ROAD_POST + DVec3::new(0.0, y, 0.0),
            Vec3::new(1.1, 0.22, 0.05),
            yaw,
            StandardMaterial::hex(0xb89a64),
        );
    }
    film_block(
        world,
        editor,
        "Carter's cart",
        ROAD_CART + DVec3::new(0.0, 0.8, 0.0),
        Vec3::new(1.5, 0.45, 2.8),
        0.25,
        preset(MaterialPreset::WoodPlanks),
    );
    film_block(
        world,
        editor,
        "Carter's cart load",
        ROAD_CART + DVec3::new(0.0, 1.3, 0.2),
        Vec3::new(1.3, 0.55, 1.6),
        0.25,
        StandardMaterial::hex(0x8a7a5a),
    );
    for (i, side) in [-0.85f64, 0.85].into_iter().enumerate() {
        let off = DVec3::new(side * 0.25f64.cos(), 0.0, -side * 0.25f64.sin());
        film_block(
            world,
            editor,
            &format!("Cart wheel {}", i + 1),
            ROAD_CART + off + DVec3::new(0.0, 0.5, 0.0),
            Vec3::new(0.12, 1.0, 1.0),
            0.25,
            StandardMaterial::hex(0x5a4430),
        );
    }
    for (name, tag, hex, at) in [
        ("Ewan Dray", "carter", 0x7a5a3a, ROAD_EWAN),
        ("Kit Fenn", "courier", 0x3a6a8a, ROAD_KIT),
        ("Ostrow", "farmer", 0x8a7a4a, ROAD_OSTROW),
    ] {
        let face = DVec3::new(3.0 - at.x, 0.0, 5.0 - at.z);
        let e = editor::spawn_with(
            world,
            editor,
            name.into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(at)
                .with_rotation(Quat::from_rotation_y(f64::atan2(-face.x, -face.z) as f32)),
        );
        world.spawn((
            Name::new(format!("{name} (stand-in body)")),
            Transform::from_xyz(0.0, 0.6, 0.0),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.3,
                    height: 1.2,
                    segments: 0,
                },
                StandardMaterial::hex(hex),
            ),
            ChildOf(e),
        ));
    }
}

/// `editor --headless --size 2560x1440 --shots <dir> --script road` (`road_before`): round 55,
/// on the road, in the law shots' market yard by day, the RPG's travel stood in (SHOT-ONLY).
/// Gerda Lowe doesn't know the way to Halfbell and names Kit Fenn, who tells it for two chits;
/// Kit sells the Road's letter, Ewan Dray a seat on his three o'clock cart. Cobb Marsh asks
/// where the player is bound (SHOT-ONLY: asked through the story's API when the shot wants him
/// to; by himself he asks anyone passing who knows his roads), and so does Hild Saddler. At
/// three the cart sets out, and the road Cobb sold is waylaid; robbed (SHOT-ONLY: the fight's
/// outcome told as the RPG tells it), a highwayman frightened into it names Cobb, the reeve
/// holds him for the court on the robber's word, and Kit pays what the letter covers. Ostrow
/// offers the old paddock. Before this round the same people have none of it to say.
pub fn road_shots(dir: String, before: bool) -> ShotScript {
    let moments = if before {
        road_before_moments()
    } else {
        road_moments()
    };
    let _ = std::fs::create_dir_all(&dir);
    let root = std::fs::canonicalize(&dir)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(&dir))
        .join("scripts");
    let setup = {
        let root = root.clone();
        move |world: &mut World, editor: &mut Editor| {
            story_courtyard(world, editor, &root, &[]);
            law_market(world, editor, &root, true, false);
            stand_in_cell_door(world);
            word_folk(world, editor);
            road_props(world, editor);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 9.5;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64, hour)
        });
        standing_stand_in_rpg(world);
        road_stand_in_rpg(world);
        fence_put_player(world, WORD_PLAYER, LAW_STALL);
        let _ = call_api(world, "story.quests", json!({}));
        let _ = call_api(world, "story.road", json!({"act": "quiet"}));
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(RoadShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: Some(if before { "conversation" } else { "road" }),
            ..Default::default()
        });
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(
            DVec3::new(4.5, 2.6, 10.0),
            LAW_STALL + DVec3::new(1.0, 0.8, 3.0),
        ),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..3600 {
        let d = director.clone();
        steps.push(Step::Do(Box::new(move |w: &mut World, e: &mut Editor| {
            let panel = w
                .get_resource::<CaseShot>()
                .map(|s| s.panel.unwrap_or("conversation"));
            if let Some(p) = panel {
                w.resource_mut::<crate::story::StoryTab>().scroll_to = Some(p.into());
            }
            d(w, e)
        })));
    }
    ShotScript::new(dir, steps)
}

/// The shared talk with `who`, the Story tab on `file` (way.yarn, home.yarn) where their
/// topics are; before this round, on talk.yarn.
pub(super) fn road_talk(world: &mut World, who: &str, file: &str) -> bool {
    if !standing_talk(world, who) {
        return false;
    }
    if !case_before(world) {
        crate::story::open(world, file);
    }
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The house on the old paddock built (SHOT-ONLY: the RPG's `home_<id>_standing` fact, as its
/// building would set it). Always true.
pub(super) fn road_house_stands(world: &mut World) -> bool {
    let _ = call_api(
        world,
        "story.facts",
        json!({"set": {"home_old_paddock_standing": 1}}),
    );
    true
}

pub(super) fn road_way_talk(world: &mut World, who: &str) -> bool {
    road_talk(world, who, "dialogue/shared/way.yarn")
}

/// The asker puts their question (SHOT-ONLY: through the story's API; by themselves they ask
/// whoever passes), the player before them, the Story tab on way.yarn.
pub(super) fn road_asked_by(world: &mut World, who: &str) -> bool {
    let Some(at) =
        named_entity(world, who).and_then(|e| world.get::<Transform>(e).map(|t| t.translation))
    else {
        return false;
    };
    let toward = DVec3::new(2.0 - at.x, 0.0, 4.0 - at.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    fence_put_player(world, DVec3::new(at.x, 0.6, at.z) + toward * 1.4, at);
    let _ = call_api(world, "story.stop", json!({}));
    let _ = call_api(world, "story.road", json!({"act": "ask", "who": who}));
    crate::story::open(world, "dialogue/shared/way.yarn");
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The story's road (null before this round).
pub(super) fn road_state(world: &mut World) -> Value {
    call_api(world, "story.road", json!({})).unwrap_or_default()
}

/// Waits for the cart by the signpost: the hours pass to just before three, then on to it.
pub(super) fn road_wait_for_cart(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    fence_put_player(world, ROAD_POST + DVec3::new(-1.4, 0.6, 1.2), ROAD_EWAN);
    let leaves = road_state(world)["bookings"][0]["leaves_h"].as_f64();
    if let Some(leaves) = leaves {
        purge_pass_until(world, leaves + 0.02);
    } else {
        purge_pass_to(world, 15.02);
    }
    let now = law_now(world);
    world.resource_mut::<RoadShot>().waylaid = Some(now);
    case_show(world, Some("road"))
}

/// Before this round: the player sets out for Halfbell from the signpost at three, and is
/// waylaid (the stood-in RPG's roll, forced).
pub(super) fn road_set_out_before(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    fence_put_player(world, ROAD_POST + DVec3::new(-1.4, 0.6, 1.2), ROAD_EWAN);
    purge_pass_to(world, 15.02);
    let _ = call_api(world, "rpg.discover", json!({"id": "halfbell"}));
    let _ = call_api(
        world,
        "rpg.travel",
        json!({"to": "halfbell", "waylaid": "bandits", "along": 0.6}),
    );
    case_show(world, Some("conversation"))
}

/// Robbed by the first highwayman (SHOT-ONLY: the fight's outcome, told as the RPG tells it).
pub(super) fn road_robbed(world: &mut World) -> bool {
    let robber = named_entity(world, "Highwayman 1");
    let me = engine_script::quest_world::player(world);
    world.write_message(engine::world::StoryEvent {
        kind: "robbed".into(),
        actor: robber,
        target: me,
        item: String::new(),
        place: "halfbell".into(),
        amount: 20.0,
    });
    case_show(world, Some("road"))
}

/// The cart's hour has come and gone (the trip waylaid), a moment after.
pub(super) fn road_after_cart(world: &mut World) -> bool {
    let now = law_now(world);
    let at = world.resource::<RoadShot>().waylaid.unwrap_or(now);
    now - at > 2.0 && named_entity(world, "Highwayman 1").is_some()
}

/// Ewan Dray and his cart, from the yard, the player gone.
pub(super) fn road_cart_view(_: &mut World) -> (DVec3, DVec3) {
    (
        ROAD_EWAN + DVec3::new(2.4, 2.0, 5.4),
        ROAD_CART + DVec3::new(-0.8, 0.9, 0.6),
    )
}

/// The road past the walls: the player and the two in their way.
pub(super) fn road_ambush_view(_: &mut World) -> (DVec3, DVec3) {
    (
        ROAD_AMBUSH + DVec3::new(4.6, 1.8, -3.6),
        ROAD_AMBUSH + DVec3::new(-0.2, 0.2, 1.6),
    )
}

/// The cell, Cobb Marsh in it.
pub(super) fn road_cell_view(world: &mut World) -> (DVec3, DVec3) {
    law_cell_view(world)
}

pub(super) fn road_moments() -> Vec<LiveMoment> {
    vec![
        // Gerda Lowe asked the way.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && road_way_talk(w, "Gerda Lowe"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_00_the_way_to_halfbell",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "The way to Halfbell?", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_01_ask_kit_fenn",
            when: |w| {
                (case_said(w, "Halfbell? Never been") && case_since(w) > 2.5)
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // Kit Fenn knows it, for two chits.
        LiveMoment {
            name: "",
            when: |w| road_way_talk(w, "Kit Fenn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "The way to Halfbell?", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_02_two_chits",
            when: case_options,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Here.", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_03_the_way_told",
            when: |w| {
                (case_said(w, "You'll see the signpost") && case_since(w) > 1.5)
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // His letter.
        LiveMoment {
            name: "",
            when: |w| road_way_talk(w, "Kit Fenn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "About the Road's letter.", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_04_the_roads_letter",
            when: case_options,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'll buy one", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        // Ewan Dray's cart.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && road_way_talk(w, "Ewan Dray"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Passage to Halfbell.", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_05_a_seat_on_the_cart",
            when: case_options,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'll take a seat", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_06_booked",
            when: |w| {
                (case_said(w, "Be by the signpost") && case_since(w) > 1.5) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // Cobb Marsh asks where the player is bound.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && road_asked_by(w, "Cobb Marsh"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_07_where_are_you_bound",
            when: case_options,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Halfbell.", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_08_halfbell",
            when: |w| {
                (case_said(w, "Halfbell! Long walk") && case_since(w) > 1.5) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // Hild Saddler only likes to know.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && road_asked_by(w, "Hild Saddler"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_options(w) && case_choose(w, "Halfbell.", None)) || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_09_she_asks_too",
            when: |w| {
                (case_said(w, "Halfbell! Long walk") && case_since(w) > 2.5) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // Three o'clock: the cart sets out, and the road Cobb sold is waylaid.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && road_wait_for_cart(w),
            camera: road_cart_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_10_up_you_get",
            when: |w| {
                purge_barked(w, "Up you get")
                    || purge_barked(w, "All aboard")
                    || case_since(w) > 20.0
            },
            camera: road_cart_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: road_after_cart,
            camera: road_ambush_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_11_they_were_waiting",
            when: |w| case_since(w) > 3.0 && road_robbed(w),
            camera: road_ambush_view,
            layout: story_layout,
        },
        // A highwayman, frightened, names who sold the road.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && road_way_talk(w, "Highwayman 1"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Who told you", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_12_who_told_you",
            when: case_options,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Somebody did", Some(true)) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_13_cobb_marsh",
            when: |w| {
                (case_said(w, "Cobb Marsh. Sold us") && case_since(w) > 2.0) || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // The reeve holds him on it.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && road_way_talk(w, "Aldous Penn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Cobb Marsh sold my road", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_14_an_approvers_word",
            when: |w| {
                (case_said(w, "Cobb Marsh will be in the lockup") && case_since(w) > 1.5)
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && case_show(w, Some("case")),
            camera: road_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_15_held",
            when: |w| case_since(w) > 3.0,
            camera: road_cell_view,
            layout: story_layout,
        },
        // The letter pays.
        LiveMoment {
            name: "",
            when: |w| road_way_talk(w, "Kit Fenn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I was robbed under", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_16_the_letter_pays",
            when: |w| {
                (case_said(w, "There. And the letter's spent") && case_since(w) > 1.5)
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // Ostrow's old paddock.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && road_talk(w, "Ostrow", "dialogue/shared/home.yarn"),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "About the old paddock.", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_17_the_old_paddock",
            when: case_options,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'll buy it.", None) || case_since(w) > 20.0,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_18_yours_fence_and_all",
            when: |w| {
                (case_said(w, "It's yours, fence and all") && case_since(w) > 2.0)
                    || case_since(w) > 20.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        // The house stands (SHOT-ONLY: the RPG's building is stood in by its fact), and Ostrow
        // brings bread and salt.
        LiveMoment {
            name: "",
            when: |w| {
                case_since(w) > 1.0
                    && road_house_stands(w)
                    && road_talk(w, "Ostrow", "dialogue/shared/home.yarn")
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w)
                    && case_choose(w, "The house on the paddock is standing.", None))
                    || case_since(w) > 25.0
            },
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_19_bread_and_salt",
            when: case_options,
            camera: standing_view,
            layout: story_layout,
        },
        // The road, all of it.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && case_show(w, Some("road")),
            camera: road_cart_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55_20_on_the_road",
            when: |w| case_since(w) > 3.0,
            camera: road_cart_view,
            layout: story_layout,
        },
    ]
}

pub(super) fn road_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && road_talk(w, "Gerda Lowe", ""),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55b_00_gerda",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && road_talk(w, "Kit Fenn", ""),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55b_01_kit_fenn",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && road_talk(w, "Ewan Dray", ""),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55b_02_ewan_dray",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && road_talk(w, "Cobb Marsh", ""),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55b_03_cobb_marsh",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && road_set_out_before(w),
            camera: road_ambush_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_since(w) > 2.0 && named_entity(w, "Highwayman 1").is_some() && road_robbed(w)
            },
            camera: road_ambush_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55b_04_waylaid",
            when: |w| case_since(w) > 3.0,
            camera: road_ambush_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && road_talk(w, "Highwayman 1", ""),
            camera: standing_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r55b_05_the_highwayman",
            when: standing_greeted,
            camera: standing_view,
            layout: story_layout,
        },
    ]
}
