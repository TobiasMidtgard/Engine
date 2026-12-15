//! The story rounds from 64 on of the Scripts tab's shot scripts (kept apart from `scripts.rs`,
//! which git keeps under 1 MiB).

use super::*;

// ------------------------------------------------- round 64: wounds before the reeve, the anvil

/// The wounds shots' SHOT-ONLY spots in the law shots' market yard, Una Vell's room against the
/// back wall and the lodge's smithy out past the pillory: where Ewan Dray and the player come to
/// blows south of the cross; where the court gathers (a step in front of the cross, toward the
/// open yard) and where the player stands at it; where they ask the reeve; the cell the one held
/// is put in; where the player passes the smithy and stands at the anvil.
const WOUNDS_EWAN: DVec3 = DVec3::new(3.3, 0.0, 1.9);
const WOUNDS_ME: DVec3 = DVec3::new(4.25, 0.6, 2.5);
const WOUNDS_COURT: DVec3 = DVec3::new(5.4, 0.0, -0.1);
const WOUNDS_AT_COURT: DVec3 = DVec3::new(8.3, 0.6, 0.9);
const WOUNDS_REEVE: DVec3 = DVec3::new(4.2, 0.0, 0.6);
const WOUNDS_BY_REEVE: DVec3 = DVec3::new(4.9, 0.6, 1.95);
const WOUNDS_HELD: DVec3 = DVec3::new(-5.05, 0.0, -3.85);
const WOUNDS_PASS: DVec3 = DVec3::new(6.9, 0.6, 1.2);
const WOUNDS_AT_ANVIL: DVec3 = DVec3::new(8.95, 0.6, -1.35);
/// Where the smith stands at the anvil, across it from the player.
const WOUNDS_GARR: DVec3 = DVec3::new(10.15, 0.0, -2.55);
const WOUNDS_YARN: &str = "dialogue/shared/wounds.yarn";

/// What the player and Ewan Dray carry and suffer, as the RPG's sheet would (SHOT-ONLY: the
/// editor has no RPG): wounds by the part of the body, the wear on what the player carries, ten
/// chits; `rpg.wounds`, `rpg.treat`, `rpg.repair` as engine_rpg answers them, `rpg.describe`,
/// `rpg.pay` and `rpg.give` counted.
#[derive(Resource, Clone)]
struct WoundsStandIn(Value);

fn wounds_zone(zone: &str, state: &str, how: &str, by: &str, wound: f64, bleeding: f64) -> Value {
    let does = match (zone, state) {
        ("left knee", "crippled") => "The joint locks: walking stiff-legged, no climbing",
        ("right forearm", "injured") => "Slower attacks",
        ("left upper arm", "injured") => "Weaker swings with that arm",
        _ => "",
    };
    json!({"zone": zone, "state": state, "how": how, "by": by, "wound": wound,
           "bleeding": bleeding, "locked": zone.ends_with("knee") && state == "crippled",
           "dressed": false, "severed": state == "severed", "does": does})
}

/// engine_rpg's healer price: a hundred a wholly ruined zone (severed ones aside), ten at least.
fn wounds_price(zones: &Value) -> u64 {
    let w: f64 = zones.as_array().map_or(0.0, |z| {
        z.iter()
            .filter(|x| x["state"] != "severed")
            .map(|x| x["wound"].as_f64().unwrap_or(0.0))
            .sum()
    });
    if w > 0.005 {
        ((w * 100.0).round() as u64).max(10)
    } else {
        0
    }
}

fn wounds_stand_in_rpg(world: &mut World) {
    world.insert_resource(WoundsStandIn(json!({
        "chits": 10, "zones": {}, "scars": [],
        "gear": [
            {"item": "arming_sword", "name": "Arming sword", "condition": 0.7, "word": "Worn", "worn": false, "weapon": true},
            {"item": "mail_shirt", "name": "Mail shirt", "condition": 0.4, "word": "Battered", "worn": true, "weapon": false},
            {"item": "leather_cap", "name": "Leather cap", "condition": 1.0, "word": "Sound", "worn": true, "weapon": false}
        ],
        "stacks": [
            {"item": "arming_sword", "name": "Arming sword", "count": 1, "value_chits": 28},
            {"item": "mail_shirt", "name": "Mail shirt", "count": 1, "value_chits": 85},
            {"item": "leather_cap", "name": "Leather cap", "count": 1, "value_chits": 12}
        ]
    })));
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.wounds", "SHOT-ONLY stand-in", "{}", |w, args| {
        let s = &w.resource::<WoundsStandIn>().0;
        let who = args["who"].as_str().unwrap_or("Player");
        let zones = s["zones"].get(who).cloned().unwrap_or(json!([]));
        let scars = if who == "Player" {
            s["scars"].clone()
        } else {
            json!([])
        };
        Ok(
            json!({"zones": zones, "scars": scars, "gear": s["gear"].clone(),
                  "healer_price": wounds_price(&zones)}),
        )
    });
    apis.register("rpg.treat", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<WoundsStandIn>();
        let who = args["who"].as_str().unwrap_or("Player").to_string();
        let zones = s.0["zones"].get(&who).cloned().unwrap_or(json!([]));
        let list = zones.as_array().cloned().unwrap_or_default();
        let kept: Vec<Value> = list
            .iter()
            .filter(|z| z["state"] == "severed")
            .cloned()
            .collect();
        match args["how"].as_str().unwrap_or_default() {
            "bandage" => {
                let dressed: Vec<Value> = list
                    .iter()
                    .map(|z| {
                        let mut z = z.clone();
                        z["dressed"] = json!(true);
                        z
                    })
                    .collect();
                s.0["zones"][&who] = json!(dressed);
                Ok(json!({"ok": true}))
            }
            "mend" => {
                s.0["zones"][&who] = json!(kept);
                Ok(json!({"ok": true}))
            }
            "healer" => {
                let scars = s.0["scars"].as_array().map_or(0, Vec::len) as u64;
                let with_scars = args["scars"] == true;
                let price = wounds_price(&zones) + if with_scars { scars * 50 } else { 0 };
                let have = s.0["chits"].as_u64().unwrap_or(0);
                if args["ask"] == true {
                    return Ok(
                        json!({"ok": true, "asked": true, "price": wounds_price(&zones),
                                     "have": have, "scars": scars, "severed": []}),
                    );
                }
                if have < price {
                    return Ok(
                        json!({"ok": false, "why": format!("{price} chits, and you have {have}")}),
                    );
                }
                s.0["chits"] = json!(have - price);
                s.0["zones"][&who] = json!(kept);
                if with_scars {
                    s.0["scars"] = json!([]);
                }
                Ok(json!({"ok": true, "price": price}))
            }
            other => Err(format!("no {other}")),
        }
    });
    apis.register("rpg.repair", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<WoundsStandIn>();
        let item = args["item"].as_str().unwrap_or_default().to_string();
        let value = s.0["stacks"]
            .as_array()
            .and_then(|st| st.iter().find(|x| x["item"] == item.as_str()))
            .and_then(|x| x["value_chits"].as_f64())
            .unwrap_or(0.0);
        let price = ((value * 0.1).ceil() as u64).max(1);
        let have = s.0["chits"].as_u64().unwrap_or(0);
        if have < price {
            return Ok(json!({"ok": false, "why": format!("{price} chits, and you have {have}")}));
        }
        s.0["chits"] = json!(have - price);
        if let Some(gear) = s.0["gear"].as_array_mut() {
            for g in gear {
                if g["item"] == item.as_str() {
                    g["condition"] = json!(1.0);
                    g["word"] = json!("Sound");
                }
            }
        }
        Ok(json!({"ok": true, "price": price, "condition": 1.0}))
    });
    apis.register("rpg.describe", "SHOT-ONLY stand-in", "{}", |w, _| {
        let s = &w.resource::<WoundsStandIn>().0;
        Ok(json!({"belongings": {"chits": s["chits"].clone(), "stacks": s["stacks"].clone()}}))
    });
    apis.register("rpg.pay", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<WoundsStandIn>();
        let have = s.0["chits"].as_u64().unwrap_or(0);
        let want = args["amount"].as_u64().unwrap_or(0);
        if want > have {
            return Ok(json!({"ok": false, "why": "You haven't the chits."}));
        }
        s.0["chits"] = json!(have - want);
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.give", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<WoundsStandIn>();
        if args["item"] == "chit" {
            let n = s.0["chits"].as_u64().unwrap_or(0) + args["count"].as_u64().unwrap_or(1);
            s.0["chits"] = json!(n);
        }
        Ok(json!({"ok": true}))
    });
}

/// Ewan Dray, the carter (talker, stand-in body), and the cudgel he comes at the player with.
fn wounds_folk(world: &mut World, editor: &mut Editor) {
    let feet = WOUNDS_EWAN;
    let d = DVec3::new(WOUNDS_ME.x - feet.x, 0.0, WOUNDS_ME.z - feet.z);
    let e = editor::spawn_with(
        world,
        editor,
        "Ewan Dray".into(),
        vec![("Talk", json!({"tags": ["carter"]}))],
        Transform::from_translation(feet)
            .with_rotation(Quat::from_rotation_y(f64::atan2(-d.x, -d.z) as f32)),
    );
    world.spawn((
        Name::new("Ewan Dray (stand-in body)"),
        Transform::from_xyz(0.0, 0.6, 0.0),
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.3,
                height: 1.2,
                segments: 0,
            },
            StandardMaterial::hex(0x7a5a3a),
        ),
        ChildOf(e),
    ));
}

/// The cudgel in Ewan's hand (SHOT-ONLY), raised; gone once the fray is over.
fn wounds_cudgel(world: &mut World) {
    let Some(e) = named_entity(world, "Ewan Dray") else {
        return;
    };
    world.spawn((
        Name::new("Ewan's cudgel"),
        Transform::from_xyz(0.34, 1.02, -0.18).with_rotation(Quat::from_rotation_x(-0.75)),
        MeshRenderer::new(
            Shape::Cylinder {
                radius: 0.035,
                height: 0.75,
                segments: 0,
            },
            StandardMaterial::hex(0x5a3e26),
        ),
        ChildOf(e),
    ));
}

/// Blood on the cobbles where the player was cut (SHOT-ONLY), a few dark drops and a smear.
fn wounds_blood(world: &mut World) {
    for (k, (x, z, r)) in [
        (0.0f64, 0.0f64, 0.09f32),
        (0.22, 0.1, 0.05),
        (-0.15, 0.24, 0.04),
        (0.35, -0.12, 0.035),
        (0.1, 0.42, 0.03),
        (-0.3, -0.05, 0.03),
    ]
    .into_iter()
    .enumerate()
    {
        world.spawn((
            Name::new(format!("Blood on the cobbles {}", k + 1)),
            Transform::from_translation(DVec3::new(
                WOUNDS_ME.x - 0.35 + x,
                0.012,
                WOUNDS_ME.z - 0.3 + z,
            )),
            MeshRenderer::new(
                Shape::Cylinder {
                    radius: r,
                    height: 0.006,
                    segments: 0,
                },
                StandardMaterial::hex(0x3a0604),
            ),
        ));
    }
}

/// Everyone with a talk but `keep` sent far off to the south-east, behind every camera of these
/// shots (sick_clear's spot is north-east, where the smithy shot looks).
fn wounds_clear(world: &mut World, keep: &[&str]) {
    let names: Vec<String> = world
        .query::<(&Name, &engine_script::quest_world::Talk)>()
        .iter(world)
        .map(|(n, _)| n.as_str().to_string())
        .filter(|n| !keep.contains(&n.as_str()))
        .collect();
    for (i, n) in names.iter().enumerate() {
        let at = DVec3::new(70.0 + 2.0 * i as f64, 0.0, 70.0);
        stranger_put(world, n, at, at + DVec3::Z);
    }
}

/// Everyone at their morning: the healer at her table, the reeve by the cross, the carter where
/// the fray will be.
fn wounds_places(world: &mut World) {
    stranger_put(world, "Una Vell", SICK_UNA, SICK_TABLE + DVec3::Z);
    stranger_put(world, "Aldous Penn", WOUNDS_REEVE, FAIR_CROSS);
}

fn wounds_blow(world: &mut World, from: &str, to: &str) {
    let me = engine_script::quest_world::player(world);
    let who = |w: &mut World, n: &str| {
        if n == "player" {
            me
        } else {
            named_entity(w, n)
        }
    };
    let (Some(f), Some(t)) = (who(world, from), who(world, to)) else {
        return;
    };
    let p = world
        .get::<Transform>(f)
        .map_or(DVec3::ZERO, |t| t.translation);
    let q = world
        .get::<Transform>(t)
        .map_or(DVec3::ZERO, |t| t.translation);
    let dir = DVec3::new(q.x - p.x, 0.0, q.z - p.z)
        .try_normalize()
        .unwrap_or(DVec3::X)
        .as_vec3();
    world.write_message(engine::world::DamageEvent {
        target: t,
        amount: 8.0,
        kind: if from == "player" {
            engine::world::DamageKind::Blunt
        } else {
            engine::world::DamageKind::Slash
        },
        point: q + DVec3::Y * 1.2,
        impulse: dir * 16.0,
        source: Some(f),
    });
}

/// The fray (once): Ewan Dray and the player face to face south of the cross, everyone with a
/// talk but the healer, the reeve, the watch and the smith sent off; Ewan's blow written as the
/// RPG's combat writes it (SHOT-ONLY: engine_world's DamageEvent).
fn wounds_fray(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        wounds_clear(
            world,
            &[
                "Una Vell",
                "Aldous Penn",
                "Ewan Dray",
                "Corran Pike",
                "Garr Holm",
            ],
        );
        wounds_places(world);
        let file = if case_before(world) {
            "dialogue/shared/talk.yarn"
        } else {
            WOUNDS_YARN
        };
        crate::story::open(world, file);
        stranger_put(world, "Ewan Dray", WOUNDS_EWAN, WOUNDS_ME);
        fence_put_player(world, WOUNDS_ME, WOUNDS_EWAN);
        wounds_cudgel(world);
        wounds_blow(world, "Ewan Dray", "player");
    }
    case_show(world, None)
}

/// The cut and the knee taken (the RPG's wounds as it would have them), and the player's blow
/// back.
fn wounds_struck_back(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        world.resource_mut::<WoundsStandIn>().0["zones"]["Player"] = json!([
            wounds_zone("right forearm", "injured", "cut", "Ewan Dray", 0.35, 0.4),
            wounds_zone("left knee", "crippled", "blow", "Ewan Dray", 0.55, 0.0)
        ]);
        wounds_blood(world);
        wounds_blow(world, "player", "Ewan Dray");
    }
    stranger_put(world, "Ewan Dray", WOUNDS_EWAN, WOUNDS_ME);
    case_show(world, None)
}

/// The bruise the player gave back (the RPG's wounds on Ewan).
fn wounds_bruised(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        world.resource_mut::<WoundsStandIn>().0["zones"]["Ewan Dray"] = json!([wounds_zone(
            "left upper arm",
            "injured",
            "blow",
            "",
            0.3,
            0.0
        )]);
    }
    stranger_put(world, "Ewan Dray", WOUNDS_EWAN, WOUNDS_ME);
    case_show(world, None)
}

/// Clean linen bound round the player's right forearm (SHOT-ONLY: a white band at the stand-in
/// capsule's side), once Una has bound it; off again once the wounds are closed.
fn wounds_linen(world: &mut World, on: bool) -> bool {
    let have = named_entity(world, "Linen on the forearm");
    match (on, have) {
        (true, None) => {
            if let Some(me) = engine_script::quest_world::player(world) {
                world.spawn((
                    Name::new("Linen on the forearm"),
                    Transform::from_xyz(0.3, 0.12, 0.06),
                    MeshRenderer::new(
                        Shape::Cylinder {
                            radius: 0.075,
                            height: 0.24,
                            segments: 0,
                        },
                        StandardMaterial::hex(0xeae4d4),
                    ),
                    ChildOf(me),
                ));
            }
        }
        (false, Some(e)) => {
            if let Ok(ent) = world.get_entity_mut(e) {
                ent.despawn();
            }
        }
        _ => {}
    }
    true
}

/// The fray over: Ewan puts the cudgel away and goes off toward the gate, about his day.
fn wounds_fray_over(world: &mut World) -> bool {
    let gone: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| n.as_str() == "Ewan's cudgel")
        .map(|(e, _)| e)
        .collect();
    for e in gone {
        if let Ok(ent) = world.get_entity_mut(e) {
            ent.despawn();
        }
    }
    stranger_put(
        world,
        "Ewan Dray",
        FAIR_GATE + DVec3::new(-0.8, 0.0, 1.4),
        FAIR_CROSS,
    );
    case_mark(world)
}

/// True once one of `needles` has stood barked for a few frames (its bubble drawn by then).
fn wounds_barked(world: &mut World, needles: &[&str]) -> bool {
    static SEEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if !needles.iter().any(|n| purge_barked(world, n)) {
        return false;
    }
    SEEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 >= 3
}

/// NPC AI's hue and cry in the yard, SHOT-ONLY: each hue is logged once (on whom, for what) and
/// let be (a `settled` story event), and its shouts taken off the screen, so the crowd's "Thief!"
/// doesn't stand over the court's lines. Answering Ewan's blow is let be by the story itself
/// (`wounds::answering`); this is for whatever else the yard's crowd shouts about.
fn wounds_hush(world: &mut World) -> bool {
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let hues: Vec<(Entity, &'static str, String)> = world
        .get_resource::<engine_npc::law::Crimes>()
        .map(|c| {
            c.hues
                .iter()
                .map(|h| (h.culprit, h.crime.name(), h.place.clone()))
                .collect()
        })
        .unwrap_or_default();
    for (e, crime, place) in hues {
        let who = world
            .get::<Name>(e)
            .map_or_else(|| format!("{e:?}"), |n| n.as_str().to_string());
        let key = format!("{who} {crime}");
        if let Ok(mut seen) = SEEN.lock()
            && !seen.contains(&key)
        {
            engine::core::log::info!(
                "wounds shots: a hue on {who} for {crime} (at {place:?}), let be"
            );
            seen.push(key);
        }
        world.write_message(engine::world::StoryEvent {
            kind: "settled".into(),
            actor: Some(e),
            target: None,
            item: "shot".into(),
            place: String::new(),
            amount: 0.0,
        });
    }
    if let Some(mut b) = world.get_resource_mut::<engine_npc::bark::Barks>() {
        b.said
            .retain(|s| !matches!(s.line.name(), "hue_and_cry" | "halt" | "fetch_guard"));
    }
    true
}

/// The two in the fray, side on from the open yard (the cross and the wall behind them).
fn wounds_fray_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Ewan Dray").unwrap_or(WOUNDS_EWAN);
    let mid = DVec3::new((p.x + q.x) * 0.5, 0.0, (p.z + q.z) * 0.5);
    let along = DVec3::new(p.x - q.x, 0.0, p.z - q.z)
        .try_normalize()
        .unwrap_or(DVec3::X);
    let mut side = DVec3::new(-along.z, 0.0, along.x);
    if side.z < 0.0 {
        side = -side;
    }
    (
        mid + side * 3.7 + DVec3::Y * 1.7,
        mid + DVec3::new(0.0, 0.7, 0.0) - side * 0.3,
    )
}

/// The shared talk with `who`, the player put at `me` before them; the Story tab on wounds.yarn
/// once this round's (before it, the shared talk).
fn wounds_talk(world: &mut World, who: &str, me: DVec3) -> bool {
    let Some(at) = bones_at(world, who) else {
        return false;
    };
    let _ = call_api(world, "story.stop", json!({}));
    fence_put_player(world, me, at);
    let file = if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        WOUNDS_YARN
    };
    fence_talk(world, who, file);
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The player and whoever they are talking to (else the healer), side on.
fn wounds_talk_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let who = call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["current"]["owner"].as_str().map(str::to_string))
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| "Una Vell".into());
    let q = bones_at(world, &who).unwrap_or(SICK_UNA);
    bones_pair(p, q)
}

/// The book: the talk over, the Story tab on this round's panel (before it, the talk's).
fn wounds_book(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let panel = if case_before(world) {
        "conversation"
    } else {
        "wounds"
    };
    case_show(world, Some(panel))
}

/// The summons (once): the clock to a little after eleven, the cudgel put away, the reeve by
/// the cross, the player at the court; those summoned walk there.
fn wounds_summons(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        let gone: Vec<Entity> = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .filter(|(_, n)| n.as_str() == "Ewan's cudgel")
            .map(|(e, _)| e)
            .collect();
        for e in gone {
            if let Ok(ent) = world.get_entity_mut(e) {
                ent.despawn();
            }
        }
        purge_pass_to(world, 11.4);
        if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
            for l in &mut barks.lines {
                l.age = l.secs;
            }
        }
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    fence_put_player(world, WOUNDS_AT_COURT, WOUNDS_COURT);
    case_show(world, None)
}

/// Noon (once): the court sits.
fn wounds_noon(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        purge_pass_to(world, 12.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    fence_put_player(world, WOUNDS_AT_COURT, WOUNDS_COURT);
    case_show(world, None)
}

/// The court from the open yard: the cross behind it, the player a little apart at the right.
fn wounds_court_view(_: &mut World) -> (DVec3, DVec3) {
    (
        WOUNDS_COURT + DVec3::new(5.3, 2.9, 6.0),
        WOUNDS_COURT + DVec3::new(-0.5, 1.0, -0.9),
    )
}

/// The one held, led to the lockup by the watch, put in the cell (SHOT-ONLY: the editor's walk
/// ends at the cell door).
fn wounds_held(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    stranger_put(world, "Ewan Dray", WOUNDS_HELD, WOUNDS_HELD + DVec3::Z);
    // Kept where put: the walk to the hold ends at the closed door.
    if let Some(e) = named_entity(world, "Ewan Dray") {
        let _ = call_api(
            world,
            "npc.errand",
            json!({"who": e.to_bits(), "off": true}),
        );
    }
    case_show(world, None)
}

/// To the healer at her table, the rest of the noon.
fn wounds_back_to_una(world: &mut World) -> bool {
    stranger_put(world, "Una Vell", SICK_UNA, SICK_TABLE + DVec3::Z);
    wounds_talk(world, "Una Vell", SICK_SEAT)
}

/// The next noon (once): the healer by the cross to swear, the reeve beside it, the player there.
fn wounds_next_noon(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        stranger_put(
            world,
            "Una Vell",
            WOUNDS_COURT + DVec3::new(0.9, 0.0, 1.0),
            WOUNDS_COURT,
        );
        stranger_put(world, "Aldous Penn", WOUNDS_REEVE, WOUNDS_COURT);
        fence_put_player(world, WOUNDS_AT_COURT, WOUNDS_COURT);
        if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
            for l in &mut barks.lines {
                l.age = l.secs;
            }
        }
        // A whole day on (the clock stands still in the shots: it is still noon).
        let day = (purge_clock(world) / 24.0).floor();
        purge_pass_until(world, (day + 1.0) * 24.0 + 12.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, None)
}

/// The fray's book: the panel on the fray, the court by the cross.
fn wounds_fray_book(world: &mut World) -> bool {
    wounds_book(world)
}

/// The player passing the smithy; their sword snaps (once: the RPG's gear_broke written as it
/// writes it, the stand-in's sword broken).
fn wounds_sword_breaks(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let _ = call_api(world, "story.stop", json!({}));
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        wounds_clear(world, &["Garr Holm"]);
        stranger_put(
            world,
            "Garr Holm",
            LODGE_ANVIL + DVec3::new(0.6, 0.0, 0.9),
            WOUNDS_PASS,
        );
        fence_put_player(world, WOUNDS_PASS, LODGE_ANVIL);
        if let Some(gear) = world.resource_mut::<WoundsStandIn>().0["gear"].as_array_mut() {
            for g in gear {
                if g["item"] == "arming_sword" {
                    g["condition"] = json!(0.0);
                    g["word"] = json!("Broken");
                }
            }
        }
        let me = engine_script::quest_world::player(world);
        world.write_message(engine::world::StoryEvent {
            kind: "gear_broke".into(),
            actor: me,
            target: None,
            item: "arming_sword".into(),
            place: String::new(),
            amount: 0.0,
        });
    }
    case_show(world, None)
}

/// The player's arming sword laid on the anvil (SHOT-ONLY props): snapped in two, or whole
/// again once mended; a blade, its guard, grip and pommel.
fn wounds_sword_on_anvil(world: &mut World, whole: bool) -> bool {
    let old: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| n.as_str().starts_with("Sword on the anvil"))
        .map(|(e, _)| e)
        .collect();
    for e in old {
        if let Ok(ent) = world.get_entity_mut(e) {
            ent.despawn();
        }
    }
    let top = LODGE_ANVIL + DVec3::new(0.0, 0.748, 0.0);
    let steel = 0xdfe4ea;
    let mut parts: Vec<(&str, DVec3, [f32; 3], f32, u32)> = vec![
        (
            "guard",
            DVec3::new(-0.34, 0.014, 0.0),
            [0.035, 0.03, 0.2],
            0.0,
            0xb08a3a,
        ),
        (
            "grip",
            DVec3::new(-0.44, 0.014, 0.0),
            [0.16, 0.034, 0.034],
            0.0,
            0x5a3a22,
        ),
        (
            "pommel",
            DVec3::new(-0.54, 0.014, 0.0),
            [0.05, 0.05, 0.05],
            0.0,
            0xb08a3a,
        ),
    ];
    if whole {
        parts.push((
            "blade",
            DVec3::new(0.06, 0.004, 0.0),
            [0.76, 0.012, 0.055],
            0.0,
            steel,
        ));
    } else {
        parts.push((
            "blade",
            DVec3::new(-0.14, 0.004, 0.0),
            [0.36, 0.012, 0.055],
            0.0,
            steel,
        ));
        parts.push((
            "tip",
            DVec3::new(0.28, 0.004, 0.11),
            [0.36, 0.012, 0.05],
            0.5,
            steel,
        ));
    }
    for (what, at, size, yaw, hex) in parts {
        world.spawn((
            Name::new(format!("Sword on the anvil ({what})")),
            Transform::from_translation(top + at).with_rotation(Quat::from_rotation_y(yaw)),
            MeshRenderer::new(Shape::Cuboid { size }, StandardMaterial::hex(hex)),
        ));
    }
    true
}

/// To the anvil: the smith behind it, the broken sword on it, the player before it.
fn wounds_anvil_talk(world: &mut World) -> bool {
    stranger_put(world, "Garr Holm", WOUNDS_GARR, WOUNDS_AT_ANVIL);
    wounds_sword_on_anvil(world, false);
    wounds_talk(world, "Garr Holm", WOUNDS_AT_ANVIL)
}

/// The smithy from the open yard, the player passing.
fn wounds_smithy_view(_: &mut World) -> (DVec3, DVec3) {
    (
        LODGE_ANVIL + DVec3::new(-3.6, 2.2, 5.2),
        LODGE_ANVIL + DVec3::new(-0.9, 0.9, 0.6),
    )
}

/// The player and the smith across the anvil, side on and close, so the sword on it reads.
fn wounds_anvil_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Garr Holm").unwrap_or(LODGE_ANVIL);
    let back = DVec3::new(p.x - q.x, 0.0, p.z - q.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let mut side = DVec3::new(back.z, 0.0, -back.x);
    if side.x + side.z < 0.0 {
        side = -side;
    }
    (
        LODGE_ANVIL + side * 2.1 + back * 0.35 + DVec3::Y * 1.55,
        LODGE_ANVIL + DVec3::Y * 0.8 + back * 0.05,
    )
}

/// The cell door from the yard: the one held behind the bars, the watch by the door.
fn wounds_cell_view(_: &mut World) -> (DVec3, DVec3) {
    (
        WOUNDS_HELD + DVec3::new(0.9, 1.95, 4.3),
        WOUNDS_HELD + DVec3::new(0.05, 0.75, 0.0),
    )
}

/// `editor --headless --size 2560x1440 --shots <dir> --script wounds`: round 64, wounds before
/// the reeve and wear at the anvil, in the law shots' market yard with Una Vell's room against
/// its back wall and the lodge's smithy past the pillory (SHOT-ONLY). Ewan Dray comes at the
/// player with a cudgel south of the cross and cuts their forearm and smashes their knee; the
/// player gives back a bruise (SHOT-ONLY: the blows written as the RPG's combat writes them,
/// the wounds as the RPG's sheet would have them), and Ewan, having started it, lets it lie. At
/// Una Vell's the player says "I'm hurt": she names each wound and whose work it was, binds the
/// bleeding for three chits, and the panel shows the body. The player takes it to the reeve;
/// at noon by the cross Una swears to the wounds for no fee, the reeve has Ewan pay the bot,
/// the healer and the days lost, in mercy for the blood (Brightwaltham, 1293), and holds him at
/// the lockup until Una swears the player out of danger, which she does the next noon once the
/// wounds are closed. Then the player's sword snaps passing the smithy (SHOT-ONLY: the RPG's
/// gear_broke written): Garr Holm hails them, names what's worn and mends it for a tenth of
/// its worth. `wounds_before`: the same yard and steps, the story as it was.
pub fn wounds_shots(dir: String, before: bool) -> ShotScript {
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
            fair_props(world, editor);
            stranger_folk(world, editor);
            sick_corner(world, editor);
            lodge_props(world, editor);
            wounds_folk(world, editor);
            wounds_places(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 8.0;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 80.0 - engine_npc::trades::MARKET_DAY as f64,
            ..engine::world::GameClock::at(engine_npc::trades::MARKET_DAY as u64 + 2, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        wounds_stand_in_rpg(world);
        lodge_light_forge(world);
        let _ = call_api(world, "story.quests", json!({}));
        let c = FAIR_CROSS;
        let p = FAIR_PILLORY;
        for args in [
            json!({"act": "quiet"}),
            json!({"act": "at", "cross": [c.x, c.y, c.z], "pillory": [p.x, p.y, p.z]}),
        ] {
            let _ = call_api(world, "story.fair", args);
        }
        let _ = call_api(
            world,
            "story.stranger",
            json!({"act": "quiet", "quiet": true}),
        );
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.bones", json!({"act": "quiet", "quiet": true}));
        let _ = call_api(world, "story.sick", json!({"act": "quiet", "quiet": true}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        let healer = SICK_TABLE + DVec3::new(-1.3, 0.0, 0.6);
        for args in [
            json!({"act": "quiet", "quiet": false}),
            json!({"act": "at", "court": at(WOUNDS_COURT), "healer": at(healer),
                   "hold": at(WOUNDS_HELD), "smithy": at(LODGE_ANVIL)}),
        ] {
            let _ = call_api(world, "story.wounds", args);
        }
        fence_put_player(world, WOUNDS_ME + DVec3::new(1.5, 0.0, 1.5), WOUNDS_EWAN);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        wounds_before_moments()
    } else {
        wounds_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(9.0, 2.6, 6.8), WOUNDS_EWAN),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..5600 {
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

/// The fray, shared by the shots and the before shots: Ewan's blow, the cut and the knee, the
/// player's blow back, the bruise.
fn wounds_fray_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && wounds_fray(w),
            camera: wounds_fray_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 0.6 && wounds_struck_back(w),
            camera: wounds_fray_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 0.6 && wounds_bruised(w),
            camera: wounds_fray_view,
            layout: story_layout,
        },
    ]
}

/// The wounds shots' moments (round 64).
fn wounds_moments() -> Vec<LiveMoment> {
    let mut m = wounds_fray_moments();
    m.extend([
        // The fray over: Ewan started it and lets it lie.
        LiveMoment {
            name: "r64_00_i_had_that_coming",
            when: |w| {
                wounds_barked(w, &["All right!", "Enough. I started it"]) || case_since(w) > 40.0
            },
            camera: wounds_fray_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && wounds_fray_over(w),
            camera: wounds_fray_view,
            layout: story_layout,
        },
        // At the healer's.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && wounds_talk(w, "Una Vell", SICK_SEAT),
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_01_im_hurt",
            when: |w| standing_greeted(w) && case_since(w) > 3.0,
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'm hurt.", None) || case_since(w) > 25.0,
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_02_each_wound_and_whose",
            when: |w| {
                (case_said(w, "To close the lot") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 18.0
            },
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Bind the bleeding.", None) || case_since(w) > 25.0,
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                stranger_said(w, "There. Clean linen", 14.0)
                    && wounds_linen(w, true)
                    && case_mark(w)
            },
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_03_bound_not_closed",
            when: |w| case_since(w) > 0.4,
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && wounds_book(w),
            camera: sick_room_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_04_where_it_hurts",
            when: |w| case_since(w) > 2.0,
            camera: sick_room_view,
            layout: story_layout,
        },
        // To the reeve.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && wounds_talk(w, "Aldous Penn", WOUNDS_BY_REEVE),
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Ewan Dray drew my blood", None))
                    || case_since(w) > 25.0
            },
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (law_options(w)
                    && case_since(w) > 1.0
                    && case_choose(w, "Take it to the court", None))
                    || case_since(w) > 25.0
            },
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_05_for_the_court_at_noon",
            when: |w| stranger_said(w, "Noon, ", 14.0),
            camera: wounds_talk_view,
            layout: story_layout,
        },
        // Noon by the cross: the court.
        LiveMoment {
            name: "",
            when: |w| wounds_hush(w) && case_since(w) > 1.5 && wounds_summons(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| wounds_hush(w) && case_since(w) > 9.0 && wounds_noon(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_06_on_my_oath_and_for_no_fee",
            when: |w| {
                wounds_hush(w) && purge_barked(w, "On my oath, and for no fee")
                    || case_since(w) > 12.0
            },
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_07_struck_first_and_drew_blood",
            when: |w| {
                wounds_hush(w) && purge_barked(w, "Ewan Dray struck first") || case_since(w) > 20.0
            },
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_08_held_till_out_of_danger",
            when: |w| {
                wounds_hush(w) && purge_barked(w, "Ewan Dray is held") || case_since(w) > 26.0
            },
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| wounds_hush(w) && case_since(w) > 9.0 && wounds_held(w),
            camera: wounds_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_09_in_the_lockup",
            when: |w| wounds_hush(w) && case_since(w) > 2.5,
            camera: wounds_cell_view,
            layout: story_layout,
        },
        // Closed at the healer's, and sworn out of danger the next noon.
        LiveMoment {
            name: "",
            when: |w| wounds_hush(w) && case_since(w) > 1.0 && wounds_back_to_una(w),
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                wounds_hush(w) && (standing_greeted(w) && case_choose(w, "I'm hurt.", None))
                    || case_since(w) > 25.0
            },
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                wounds_hush(w)
                    && (law_options(w)
                        && case_since(w) > 1.0
                        && case_choose(w, "Close them.", None))
                    || case_since(w) > 25.0
            },
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                wounds_hush(w) && stranger_said(w, "Bite on this", 14.0) && wounds_linen(w, false)
            },
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| wounds_hush(w) && case_since(w) > 1.5 && wounds_next_noon(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_10_sworn_out_of_danger",
            when: |w| {
                wounds_hush(w) && purge_barked(w, "Then Ewan Dray goes home")
                    || case_since(w) > 14.0
            },
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| wounds_hush(w) && case_since(w) > 2.0 && wounds_fray_book(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_11_who_struck_first",
            when: |w| wounds_hush(w) && case_since(w) > 2.0,
            camera: wounds_court_view,
            layout: story_layout,
        },
        // The anvil.
        LiveMoment {
            name: "",
            when: |w| wounds_hush(w) && case_since(w) > 1.0 && wounds_sword_breaks(w),
            camera: wounds_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_12_broken_is_not_lost",
            when: |w| {
                wounds_hush(w)
                    && ((purge_barked(w, "That arming sword")
                        || purge_barked(w, "Saw your arming sword"))
                        && case_since(w) > 0.8)
                    || case_since(w) > 12.0
            },
            camera: wounds_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| wounds_hush(w) && case_since(w) > 2.5 && wounds_anvil_talk(w),
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                wounds_hush(w)
                    && (standing_greeted(w) && case_choose(w, "Can you mend this?", None))
                    || case_since(w) > 25.0
            },
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_13_on_the_anvil",
            when: |w| {
                wounds_hush(w)
                    && (case_said(w, "Broken's not lost") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 18.0
            },
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                wounds_hush(w)
                    && (case_choose(w, "Mend all of it.", None) && wounds_sword_on_anvil(w, true))
                    || case_since(w) > 25.0
            },
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_14_sound_again",
            when: |w| wounds_hush(w) && stranger_said(w, "All of it, sound again", 14.0),
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| wounds_hush(w) && case_since(w) > 2.0 && wounds_book(w),
            camera: wounds_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_15_the_smiths_book",
            when: |w| wounds_hush(w) && case_since(w) > 2.0,
            camera: wounds_smithy_view,
            layout: story_layout,
        },
    ]);
    m
}

/// Before this round: the same fray, healer, noon and smith, the story as it was (nobody lets
/// it lie or takes it up, the healer has nothing to say of wounds, no court, no word from the
/// smith of a broken blade).
fn wounds_before_moments() -> Vec<LiveMoment> {
    let mut m = wounds_fray_moments();
    m.extend([
        LiveMoment {
            name: "r64b_00_blood_and_nothing_after",
            when: |w| case_since(w) > 24.0,
            camera: wounds_fray_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && wounds_fray_over(w),
            camera: wounds_fray_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && wounds_talk(w, "Una Vell", SICK_SEAT),
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64b_01_the_healer_sees_nothing",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && wounds_summons(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 6.0 && wounds_noon(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64b_02_noon_and_no_court",
            when: |w| case_since(w) > 10.0,
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && wounds_sword_breaks(w),
            camera: wounds_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 6.0 && wounds_anvil_talk(w),
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64b_03_the_smith_says_nothing",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: wounds_anvil_view,
            layout: story_layout,
        },
    ]);
    m
}
