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

/// Ewan Dray, the carter (talker, stand-in body), and the cudgel they come at the player with.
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

/// Everyone at their morning: the healer at their table, the reeve by the cross, the carter where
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

/// The fray over: Ewan puts the cudgel away and goes off toward the gate, about their day.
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

/// To the healer at their table, the rest of the noon.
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
/// Una Vell's the player says "I'm hurt": they name each wound and whose work it was, binds the
/// bleeding for three chits, and the panel shows the body. The player takes it to the reeve;
/// at noon by the cross Una swears to the wounds for no fee, the reeve has Ewan pay the bot,
/// the healer and the days lost, in mercy for the blood (Brightwaltham, 1293), and holds Ewan at
/// the lockup until Una swears the player out of danger, which they do the next noon once the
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
            when: |w| case_since(w) > 1.5 && wounds_summons(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 9.0 && wounds_noon(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_06_on_my_oath_and_for_no_fee",
            when: |w| purge_barked(w, "On my oath, and for no fee") || case_since(w) > 12.0,
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_07_struck_first_and_drew_blood",
            when: |w| purge_barked(w, "Ewan Dray struck first") || case_since(w) > 20.0,
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_08_held_till_out_of_danger",
            when: |w| purge_barked(w, "Ewan Dray is held") || case_since(w) > 26.0,
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 9.0 && wounds_held(w),
            camera: wounds_cell_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_09_in_the_lockup",
            when: |w| case_since(w) > 2.5,
            camera: wounds_cell_view,
            layout: story_layout,
        },
        // Closed at the healer's, and sworn out of danger the next noon.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && wounds_back_to_una(w),
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I'm hurt.", None)) || case_since(w) > 25.0
            },
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (law_options(w) && case_since(w) > 1.0 && case_choose(w, "Close them.", None))
                    || case_since(w) > 25.0
            },
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| stranger_said(w, "Bite on this", 14.0) && wounds_linen(w, false),
            camera: wounds_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && wounds_next_noon(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_10_sworn_out_of_danger",
            when: |w| purge_barked(w, "Then Ewan Dray goes home") || case_since(w) > 14.0,
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && wounds_fray_book(w),
            camera: wounds_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_11_who_struck_first",
            when: |w| case_since(w) > 2.0,
            camera: wounds_court_view,
            layout: story_layout,
        },
        // The anvil.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && wounds_sword_breaks(w),
            camera: wounds_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_12_broken_is_not_lost",
            when: |w| {
                ((purge_barked(w, "That arming sword") || purge_barked(w, "Saw your arming sword"))
                    && case_since(w) > 0.8)
                    || case_since(w) > 12.0
            },
            camera: wounds_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && wounds_anvil_talk(w),
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Can you mend this?", None))
                    || case_since(w) > 25.0
            },
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_13_on_the_anvil",
            when: |w| {
                (case_said(w, "Broken's not lost") && law_options(w) && case_since(w) > 1.0)
                    || case_since(w) > 18.0
            },
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_choose(w, "Mend all of it.", None) && wounds_sword_on_anvil(w, true))
                    || case_since(w) > 25.0
            },
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_14_sound_again",
            when: |w| stranger_said(w, "All of it, sound again", 14.0),
            camera: wounds_anvil_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && wounds_book(w),
            camera: wounds_smithy_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r64_15_the_smiths_book",
            when: |w| case_since(w) > 2.0,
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

// ------------------------------------------- round 65: armed in the market, the view of arms

/// The arms shots' SHOT-ONLY spots in the law shots' market yard: where the player stands
/// armed south of the cross on the first market morning and Ewan Dray passes them, where the
/// watch comes from (the yard's south-west), the reeve's trestle east of the cross the taken
/// arms are laid on and the reeve behind it, where Imke Dunmore keeps out of the way that morning, their spot at
/// Halfbell's door the next, where the player stands before them, and their bar behind them.
const ARMS_ME: DVec3 = DVec3::new(4.0, 0.6, 2.4);
const ARMS_EWAN: DVec3 = DVec3::new(6.4, 0.0, 2.9);
const ARMS_CORRAN_FROM: DVec3 = DVec3::new(0.4, 0.0, 5.4);
const ARMS_TRESTLE: DVec3 = DVec3::new(6.3, 0.0, -0.6);
const ARMS_TRESTLE_TOP: f64 = 0.78;
const ARMS_REEVE: DVec3 = DVec3::new(6.3, 0.0, -1.35);
/// Where the watch and the host stand at the noon court, and the player.
const ARMS_COURT_WATCH: DVec3 = DVec3::new(5.1, 0.0, 0.3);
const ARMS_COURT_HOST: DVec3 = DVec3::new(7.6, 0.0, 0.0);
const ARMS_AT_COURT: DVec3 = DVec3::new(8.3, 0.6, 0.9);
const ARMS_IMKE_AWAY: DVec3 = DVec3::new(12.8, 0.0, 5.0);
const ARMS_IMKE: DVec3 = DVec3::new(11.0, 0.0, 3.4);
const ARMS_BY_IMKE: DVec3 = DVec3::new(9.5, 0.6, 3.0);
const ARMS_BAR: DVec3 = DVec3::new(11.9, 0.0, 2.5);
const ARMS_BAR_TOP: f64 = 0.95;
/// The view: the constable before the cross and the reeve at their trestle, facing the
/// households' row south of them (the player at its east end, nearest the yard); that evening
/// Wenna Kell in the open yard with the player before them, the reeve back at their trestle out of
/// earshot.
const ARMS_CONSTABLE: DVec3 = DVec3::new(3.7, 0.0, 0.1);
const ARMS_VIEW_REEVE: DVec3 = ARMS_REEVE;
const ARMS_ROW_Z: f64 = 1.9;
const ARMS_ROW_X: [f64; 8] = [1.5, 2.42, 3.34, 4.26, 5.18, 6.1, 7.02, 8.0];
const ARMS_WENNA: DVec3 = DVec3::new(5.6, 0.0, 2.9);
const ARMS_BY_WENNA: DVec3 = ARMS_ME;
const ARMS_EVENING_REEVE: DVec3 = DVec3::new(7.6, 0.0, -1.9);
const ARMS_CLOAK: u32 = 0x45603a;
const ARMS_YARN: &str = "dialogue/shared/arms.yarn";
/// The view's households the yard has no one for (SHOT-ONLY stand-in bodies): name, talk tag,
/// colour.
const ARMS_HOUSEHOLDS: [(&str, &str, u32); 5] = [
    ("Ostrow", "farmer", 0x8a7a4a),
    ("Wenna Kell", "innkeeper", 0xa05a5a),
    ("Edda Brand", "forester", 0x4f5b38),
    ("Orm Saddler", "gardener", 0x8a8a5a),
    ("Perrin Dace", "fisherman", 0x5a7a8a),
];
/// The row's order, west to east (the player last).
const ARMS_ROW: [&str; 7] = [
    "Ostrow",
    "Wenna Kell",
    "Imke Dunmore",
    "Edda Brand",
    "Garr Holm",
    "Orm Saddler",
    "Perrin Dace",
];

/// What the player carries, as the RPG's belongings would have it (SHOT-ONLY: the editor has
/// no RPG): an arming sword in hand, a battered mail shirt on, forty-five chits; arms handed to
/// someone (`rpg.give_to`) kept under their name and handed back whole (`rpg.hand_back`), the
/// wool cloak taken off Wenna Kell's peg that the shots put on them for the evening, and
/// `rpg.confiscate`, `rpg.pay`, `rpg.give`, `rpg.wounds`, `rpg.titles`, `rpg.jail` as the RPG
/// answers them.
#[derive(Resource, Clone)]
struct ArmsStandIn(Value);

fn arms_stand_in_rpg(world: &mut World) {
    world.insert_resource(ArmsStandIn(json!({
        "chits": 45, "with": {}, "confiscated": [],
        "stacks": [
            {"item": "arming_sword", "name": "Arming sword", "category": "weapon", "count": 1,
             "worn": "main_hand", "condition": 0.9, "value_chits": 80, "weight_kg": 1.2},
            {"item": "mail_shirt", "name": "Mail shirt", "category": "armour", "count": 1,
             "worn": "body", "condition": 0.4, "value_chits": 88, "weight_kg": 5.25}
        ]
    })));
    let mut apis = world.resource_mut::<engine::core::registry::ApiRegistry>();
    apis.register("rpg.describe", "SHOT-ONLY stand-in", "{}", |w, _| {
        let s = &w.resource::<ArmsStandIn>().0;
        Ok(json!({"belongings": {"chits": s["chits"].clone(), "stacks": s["stacks"].clone()}}))
    });
    apis.register("rpg.unequip", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<ArmsStandIn>();
        if let Some(st) = s.0["stacks"].as_array_mut() {
            for x in st.iter_mut().filter(|x| x["item"] == args["item"]) {
                x["was_worn"] = x["worn"].clone();
                x["worn"] = Value::Null;
            }
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.give_to", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<ArmsStandIn>();
        let who = args["who"].as_str().unwrap_or_default().to_string();
        let Some(st) = s.0["stacks"].as_array_mut() else {
            return Ok(json!({"ok": false}));
        };
        let Some(i) = st.iter().position(|x| x["item"] == args["item"]) else {
            return Ok(json!({"ok": false}));
        };
        let x = st.remove(i);
        if s.0["with"].get(&who).is_none() {
            s.0["with"][&who] = json!([]);
        }
        if let Some(held) = s.0["with"][&who].as_array_mut() {
            held.push(x);
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.hand_back", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<ArmsStandIn>();
        let from = args["from"].as_str().unwrap_or_default().to_string();
        let Some(held) = s.0["with"].get_mut(&from).and_then(Value::as_array_mut) else {
            return Ok(json!({"ok": false}));
        };
        let Some(i) = held.iter().position(|x| x["item"] == args["item"]) else {
            return Ok(json!({"ok": false}));
        };
        let mut x = held.remove(i);
        // Put on again when asked, as it was worn when taken.
        if args["wear"] == true {
            x["worn"] = x["was_worn"].clone();
        }
        if let Some(st) = s.0["stacks"].as_array_mut() {
            st.push(x);
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.pay", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<ArmsStandIn>();
        let have = s.0["chits"].as_u64().unwrap_or(0);
        let want = args["amount"].as_u64().unwrap_or(0);
        if want > have {
            return Ok(json!({"ok": false, "why": "You haven't the chits."}));
        }
        s.0["chits"] = json!(have - want);
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.give", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<ArmsStandIn>();
        if args["item"] == "chit" {
            let n = s.0["chits"].as_u64().unwrap_or(0) + args["count"].as_u64().unwrap_or(1);
            s.0["chits"] = json!(n);
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.confiscate", "SHOT-ONLY stand-in", "{}", |w, args| {
        let mut s = w.resource_mut::<ArmsStandIn>();
        let owner = args["owner"].clone();
        let Some(st) = s.0["stacks"].as_array_mut() else {
            return Ok(json!({"ok": false}));
        };
        let taken: Vec<Value> = st
            .iter()
            .filter(|x| x["stolen_from"] == owner)
            .cloned()
            .collect();
        st.retain(|x| x["stolen_from"] != owner);
        if let Some(c) = s.0["confiscated"].as_array_mut() {
            c.extend(taken);
        }
        Ok(json!({"ok": true}))
    });
    apis.register("rpg.wounds", "SHOT-ONLY stand-in", "{}", |_, _| {
        Ok(json!({"zones": [], "scars": [], "gear": []}))
    });
    apis.register("rpg.titles", "SHOT-ONLY stand-in", "{}", |_, _| {
        Ok(json!({"titles": []}))
    });
    apis.register("rpg.jail", "SHOT-ONLY stand-in", "{}", |_, _| {
        Ok(json!({"ok": true}))
    });
}

/// Wenna Kell's wool cloak, off their peg, on the player's back (SHOT-ONLY: the evening's stack).
fn arms_put_on_cloak(world: &mut World) {
    if let Some(mut s) = world.get_resource_mut::<ArmsStandIn>()
        && let Some(st) = s.0["stacks"].as_array_mut()
        && !st.iter().any(|x| x["item"] == "wool_cloak")
    {
        st.push(
            json!({"item": "wool_cloak", "name": "Wool cloak", "category": "clothing",
                       "count": 1, "worn": "cloak", "condition": 1.0, "value_chits": 14,
                       "weight_kg": 1.4, "stolen_from": "Wenna Kell"}),
        );
    }
}

/// The view's households the yard lacks (talkers with stand-in bodies), parked off-shot.
fn arms_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in ARMS_HOUSEHOLDS.iter().enumerate() {
        let feet = DVec3::new(90.0 + 2.0 * i as f64, 0.0, 70.0);
        let e = editor::spawn_with(
            world,
            editor,
            (*name).into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet),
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
                StandardMaterial::hex(*hex),
            ),
            ChildOf(e),
        ));
    }
}

/// One piece of a prop (SHOT-ONLY), a child of `parent` (or loose in the yard).
#[allow(clippy::too_many_arguments)]
fn arms_part(
    world: &mut World,
    parent: Option<Entity>,
    name: String,
    shape: Shape,
    hex: u32,
    at: DVec3,
    rot: Quat,
    scale: Vec3,
) {
    let t = Transform::from_translation(at)
        .with_rotation(rot)
        .with_scale(scale);
    let m = MeshRenderer::new(shape, StandardMaterial::hex(hex));
    match parent {
        Some(p) => {
            world.spawn((Name::new(name), t, m, ChildOf(p)));
        }
        None => {
            world.spawn((Name::new(name), t, m));
        }
    }
}

fn arms_despawn(world: &mut World, prefix: &str) {
    let gone: Vec<Entity> = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .filter(|(_, n)| n.as_str().starts_with(prefix))
        .map(|(e, _)| e)
        .collect();
    for e in gone {
        if let Ok(ent) = world.get_entity_mut(e) {
            ent.despawn();
        }
    }
}

const ARMS_STEEL: u32 = 0xdfe4ea;
const ARMS_MAIL: u32 = 0x7d848c;
const ARMS_WOOD: u32 = 0x6a4a2e;

/// A sword in the right hand, point down and a little forward: blade, guard, grip, pommel
/// (`hand` in the holder's own frame).
fn arms_sword_in_hand(world: &mut World, who: Entity, tag: &str, hand: DVec3) {
    let dir = Vec3::new(0.0, -0.82, -0.57).normalize();
    let q = Quat::from_rotation_arc(Vec3::Y, dir);
    let d = dir.as_dvec3();
    for (what, off, size, hex) in [
        ("blade", 0.36, [0.068, 0.64, 0.016], ARMS_STEEL),
        ("guard", 0.03, [0.22, 0.036, 0.036], 0xb08a3a),
        ("grip", -0.06, [0.036, 0.14, 0.036], 0x5a3a22),
        ("pommel", -0.15, [0.062, 0.062, 0.062], 0xb08a3a),
    ] {
        arms_part(
            world,
            Some(who),
            format!("{tag} sword {what}"),
            Shape::Cuboid { size },
            hex,
            hand + d * off,
            q,
            Vec3::ONE,
        );
    }
}

/// A mail shirt over the body (grey rings from the shoulders to the thighs over the stand-in,
/// a darker hem), with dark rents if battered.
fn arms_mail_on(world: &mut World, who: Entity, tag: &str, base_y: f64, battered: bool) {
    arms_part(
        world,
        Some(who),
        format!("{tag} mail shirt"),
        Shape::Cylinder {
            radius: 0.322,
            height: 0.62,
            segments: 0,
        },
        ARMS_MAIL,
        DVec3::new(0.0, base_y + 0.61, 0.0),
        Quat::IDENTITY,
        Vec3::ONE,
    );
    arms_part(
        world,
        Some(who),
        format!("{tag} mail shoulders"),
        Shape::Sphere {
            radius: 0.322,
            segments: 0,
        },
        ARMS_MAIL,
        DVec3::new(0.0, base_y + 0.9, 0.0),
        Quat::IDENTITY,
        Vec3::new(1.0, 0.5, 1.0),
    );
    arms_part(
        world,
        Some(who),
        format!("{tag} mail hem"),
        Shape::Cylinder {
            radius: 0.328,
            height: 0.035,
            segments: 0,
        },
        0x5a6068,
        DVec3::new(0.0, base_y + 0.315, 0.0),
        Quat::IDENTITY,
        Vec3::ONE,
    );
    if battered {
        for (k, (x, y, z)) in [
            (0.28, 0.78, -0.16),
            (0.31, 0.58, 0.08),
            (-0.12, 0.84, -0.3),
            (0.2, 0.48, -0.25),
            (0.12, 0.66, 0.3),
        ]
        .into_iter()
        .enumerate()
        {
            arms_part(
                world,
                Some(who),
                format!("{tag} mail rent {k}"),
                Shape::Sphere {
                    radius: 0.05,
                    segments: 0,
                },
                0x2a2420,
                DVec3::new(x, base_y + y, z),
                Quat::IDENTITY,
                Vec3::new(1.0, 1.5, 1.0),
            );
        }
    }
}

/// A spear at the right side (its head rusted through, or bright).
fn arms_spear(world: &mut World, who: Entity, tag: &str, rusted: bool) {
    arms_part(
        world,
        Some(who),
        format!("{tag} spear shaft"),
        Shape::Cylinder {
            radius: 0.018,
            height: 1.62,
            segments: 0,
        },
        ARMS_WOOD,
        DVec3::new(0.36, 0.81, -0.06),
        Quat::IDENTITY,
        Vec3::ONE,
    );
    arms_part(
        world,
        Some(who),
        format!("{tag} spear head"),
        Shape::Cone {
            radius: 0.04,
            height: 0.2,
            segments: 0,
        },
        if rusted { 0x7a3a18 } else { ARMS_STEEL },
        DVec3::new(0.36, 1.72, -0.06),
        Quat::IDENTITY,
        Vec3::ONE,
    );
}

/// A bow upright at the right side, its belly forward; strung, or not.
fn arms_bow(world: &mut World, who: Entity, tag: &str, long: bool, strung: bool) {
    let r = if long { 1.0 } else { 0.85 };
    let half = 0.62f64;
    let base = DVec3::new(0.38, 0.66, -0.02);
    let n = 8;
    let seg = r * 2.0 * half / n as f64;
    for i in 0..n {
        let a = -half + (i as f64 + 0.5) * 2.0 * half / n as f64;
        let at = base + DVec3::new(0.0, r * a.sin(), -(r * a.cos() - r * half.cos()));
        arms_part(
            world,
            Some(who),
            format!("{tag} bow stave {i}"),
            Shape::Cuboid {
                size: [0.03, (seg + 0.02) as f32, 0.026],
            },
            0x8a5a2a,
            at,
            Quat::from_rotation_x(-a as f32),
            Vec3::ONE,
        );
    }
    if strung {
        arms_part(
            world,
            Some(who),
            format!("{tag} bow string"),
            Shape::Cylinder {
                radius: 0.004,
                height: (2.0 * r * half.sin()) as f32,
                segments: 0,
            },
            0xe8e0c8,
            base,
            Quat::IDENTITY,
            Vec3::ONE,
        );
    }
}

/// A sheaf of arrows in a quiver at the back.
fn arms_quiver(world: &mut World, who: Entity, tag: &str) {
    let q = Quat::from_rotation_z(-0.35);
    arms_part(
        world,
        Some(who),
        format!("{tag} quiver"),
        Shape::Cylinder {
            radius: 0.06,
            height: 0.46,
            segments: 0,
        },
        0x5a3a22,
        DVec3::new(0.1, 0.78, 0.31),
        q,
        Vec3::ONE,
    );
    arms_part(
        world,
        Some(who),
        format!("{tag} fletchings"),
        Shape::Cylinder {
            radius: 0.055,
            height: 0.1,
            segments: 0,
        },
        0xe8e4dc,
        DVec3::new(0.18, 1.05, 0.31),
        q,
        Vec3::ONE,
    );
}

/// An iron cap on the head.
fn arms_cap(world: &mut World, who: Entity, tag: &str, base_y: f64) {
    arms_part(
        world,
        Some(who),
        format!("{tag} iron cap"),
        Shape::Sphere {
            radius: 0.27,
            segments: 0,
        },
        0x5e6268,
        DVec3::new(0.0, base_y + 1.08, 0.0),
        Quat::IDENTITY,
        Vec3::new(1.0, 0.55, 1.0),
    );
}

/// A padded jack, quilted.
fn arms_jack(world: &mut World, who: Entity, tag: &str) {
    arms_part(
        world,
        Some(who),
        format!("{tag} padded jack"),
        Shape::Capsule {
            radius: 0.314,
            height: 0.68,
            segments: 0,
        },
        0xc4ac7c,
        DVec3::new(0.0, 0.68, 0.0),
        Quat::IDENTITY,
        Vec3::ONE,
    );
    for (k, y) in [0.5, 0.64, 0.78].into_iter().enumerate() {
        arms_part(
            world,
            Some(who),
            format!("{tag} jack quilting {k}"),
            Shape::Cylinder {
                radius: 0.319,
                height: 0.014,
                segments: 0,
            },
            0x8a7448,
            DVec3::new(0.0, y, 0.0),
            Quat::IDENTITY,
            Vec3::ONE,
        );
    }
}

/// A bill: a hooked blade on a long shaft.
fn arms_bill(world: &mut World, who: Entity, tag: &str) {
    arms_part(
        world,
        Some(who),
        format!("{tag} bill shaft"),
        Shape::Cylinder {
            radius: 0.02,
            height: 1.5,
            segments: 0,
        },
        ARMS_WOOD,
        DVec3::new(0.36, 0.75, -0.06),
        Quat::IDENTITY,
        Vec3::ONE,
    );
    arms_part(
        world,
        Some(who),
        format!("{tag} bill blade"),
        Shape::Cuboid {
            size: [0.016, 0.28, 0.1],
        },
        0x9aa0a6,
        DVec3::new(0.36, 1.58, -0.11),
        Quat::IDENTITY,
        Vec3::ONE,
    );
    arms_part(
        world,
        Some(who),
        format!("{tag} bill hook"),
        Shape::Cuboid {
            size: [0.016, 0.1, 0.07],
        },
        0x9aa0a6,
        DVec3::new(0.36, 1.48, -0.19),
        Quat::from_rotation_x(0.7),
        Vec3::ONE,
    );
}

/// What the player carries on them now (SHOT-ONLY props, from the stand-in's stacks): the
/// sword in the right hand, the battered mail shirt, the wool cloak.
fn arms_player_gear(world: &mut World) -> bool {
    arms_despawn(world, "Arms on the player");
    let Some(me) = engine_script::quest_world::player(world) else {
        return true;
    };
    let worn = |w: &World, item: &str| {
        w.get_resource::<ArmsStandIn>().is_some_and(|s| {
            s.0["stacks"]
                .as_array()
                .is_some_and(|st| st.iter().any(|x| x["item"] == item && !x["worn"].is_null()))
        })
    };
    let tag = "Arms on the player";
    // A cloak over the mail hides it (its rents would show through the cloth).
    if worn(world, "mail_shirt") && !worn(world, "wool_cloak") {
        arms_mail_on(world, me, tag, -0.6, true);
    }
    if worn(world, "arming_sword") {
        arms_sword_in_hand(world, me, tag, DVec3::new(0.35, 0.0, -0.05));
    }
    if worn(world, "wool_cloak") {
        // A shell over the body (and the mail) from the shoulders to the knee, its shoulders
        // rounded, a hood fallen on the back and a brass clasp at the throat.
        for (what, shape, at, scale, hex) in [
            (
                "body",
                Shape::Cylinder {
                    radius: 0.342,
                    height: 0.78,
                    segments: 0,
                },
                DVec3::new(0.0, -0.6 + 0.62, 0.0),
                Vec3::ONE,
                ARMS_CLOAK,
            ),
            (
                "shoulders",
                Shape::Sphere {
                    radius: 0.342,
                    segments: 0,
                },
                DVec3::new(0.0, -0.6 + 0.98, 0.0),
                Vec3::new(1.0, 0.55, 1.0),
                ARMS_CLOAK,
            ),
            (
                "hood",
                Shape::Sphere {
                    radius: 0.17,
                    segments: 0,
                },
                DVec3::new(0.0, -0.6 + 1.08, 0.27),
                Vec3::new(1.2, 0.7, 0.8),
                0x3a5030,
            ),
            (
                "clasp",
                Shape::Sphere {
                    radius: 0.035,
                    segments: 0,
                },
                DVec3::new(0.0, -0.6 + 1.1, -0.2),
                Vec3::ONE,
                0xc8a050,
            ),
        ] {
            arms_part(
                world,
                Some(me),
                format!("{tag} cloak {what}"),
                shape,
                hex,
                at,
                Quat::IDENTITY,
                scale,
            );
        }
    }
    true
}

/// The sword and the mail laid on a table top at `at` (or taken up).
fn arms_laid(world: &mut World, at: Option<DVec3>) -> bool {
    arms_despawn(world, "Arms laid");
    let Some(top) = at else {
        return true;
    };
    for (what, off, size, hex) in [
        (
            "blade",
            DVec3::new(0.12, 0.006, -0.12),
            [0.56f32, 0.012, 0.05],
            ARMS_STEEL,
        ),
        (
            "guard",
            DVec3::new(-0.18, 0.016, -0.12),
            [0.03, 0.03, 0.19],
            0xb08a3a,
        ),
        (
            "grip",
            DVec3::new(-0.26, 0.016, -0.12),
            [0.13, 0.032, 0.032],
            0x5a3a22,
        ),
        (
            "pommel",
            DVec3::new(-0.34, 0.025, -0.12),
            [0.05, 0.05, 0.05],
            0xb08a3a,
        ),
        (
            "mail",
            DVec3::new(0.05, 0.045, 0.13),
            [0.46, 0.09, 0.3],
            ARMS_MAIL,
        ),
        (
            "mail rent",
            DVec3::new(0.16, 0.092, 0.17),
            [0.08, 0.01, 0.06],
            0x2a2420,
        ),
    ] {
        arms_part(
            world,
            None,
            format!("Arms laid ({what})"),
            Shape::Cuboid { size },
            hex,
            top + off,
            Quat::IDENTITY,
            Vec3::ONE,
        );
    }
    true
}

/// The reeve's trestle by the cross and Imke's bar at Halfbell's door (SHOT-ONLY).
fn arms_tables(world: &mut World) {
    let t = ARMS_TRESTLE;
    for (what, at, size, hex) in [
        (
            "top",
            DVec3::new(0.0, ARMS_TRESTLE_TOP - 0.025, 0.0),
            [1.3f32, 0.05, 0.62],
            0x8a6a44,
        ),
        (
            "leg west",
            DVec3::new(-0.52, 0.375, 0.0),
            [0.06, 0.75, 0.5],
            ARMS_WOOD,
        ),
        (
            "leg east",
            DVec3::new(0.52, 0.375, 0.0),
            [0.06, 0.75, 0.5],
            ARMS_WOOD,
        ),
    ] {
        arms_part(
            world,
            None,
            format!("Reeve's trestle {what}"),
            Shape::Cuboid { size },
            hex,
            t + at,
            Quat::IDENTITY,
            Vec3::ONE,
        );
    }
    let b = ARMS_BAR;
    for (what, at, size, hex) in [
        (
            "front",
            DVec3::new(0.0, (ARMS_BAR_TOP - 0.04) * 0.5, 0.0),
            [1.2f32, (ARMS_BAR_TOP - 0.04) as f32, 0.5],
            0x5a3e26,
        ),
        (
            "top",
            DVec3::new(0.0, ARMS_BAR_TOP - 0.02, 0.0),
            [1.3, 0.04, 0.6],
            0x8a6a44,
        ),
    ] {
        arms_part(
            world,
            None,
            format!("Halfbell's bar {what}"),
            Shape::Cuboid { size },
            hex,
            b + at,
            Quat::IDENTITY,
            Vec3::ONE,
        );
    }
}

/// The households' arms for the view (SHOT-ONLY props on their stand-ins), or taken off.
fn arms_household_gear(world: &mut World, on: bool) {
    arms_despawn(world, "Arms of ");
    if !on {
        return;
    }
    for who in ARMS_ROW {
        let Some(e) = named_entity(world, who) else {
            continue;
        };
        let tag = format!("Arms of {who}:");
        match who {
            "Ostrow" => {
                arms_bill(world, e, &tag);
                arms_quiver(world, e, &tag);
            }
            "Wenna Kell" => arms_spear(world, e, &tag, false),
            "Imke Dunmore" => {
                arms_jack(world, e, &tag);
                arms_cap(world, e, &tag, 0.0);
                arms_spear(world, e, &tag, false);
            }
            "Edda Brand" => {
                arms_bow(world, e, &tag, true, true);
                arms_quiver(world, e, &tag);
            }
            "Garr Holm" => {
                arms_mail_on(world, e, &tag, 0.0, false);
                arms_cap(world, e, &tag, 0.0);
                arms_sword_in_hand(world, e, &tag, DVec3::new(0.35, 0.6, -0.05));
            }
            "Orm Saddler" => arms_spear(world, e, &tag, true),
            "Perrin Dace" => arms_bow(world, e, &tag, false, false),
            _ => {}
        }
    }
}

fn arms_state(world: &mut World) -> Value {
    call_api(world, "story.arms", json!({})).unwrap_or_default()
}

/// The arms shots' talk with `who`, the player put at `me` before them; the Story tab on
/// arms.yarn (before this round, the shared talk).
fn arms_talk(world: &mut World, who: &str, me: DVec3) -> bool {
    let Some(at) = bones_at(world, who) else {
        return false;
    };
    let _ = call_api(world, "story.stop", json!({}));
    fence_put_player(world, me, at);
    let file = if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        ARMS_YARN
    };
    fence_talk(world, who, file);
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// True once a line starting with one of `needles` has stood barked for a few frames.
fn arms_barked(world: &mut World, needles: &[&str]) -> bool {
    static SEEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if !needles.iter().any(|n| purge_barked(world, n)) {
        SEEN.store(0, std::sync::atomic::Ordering::SeqCst);
        return false;
    }
    SEEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1 >= 3
}

/// The first market morning (once): everyone but the watch, the reeve, the carter, the smith
/// and the host sent off; the reeve behind the trestle, the watch by the gate, Imke out of the
/// way at Halfbell's door, Ewan passing; the player south of the cross with their sword out
/// and their mail on. The story's arms take notice from now.
fn arms_market(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        wounds_clear(
            world,
            &[
                "Corran Pike",
                "Aldous Penn",
                "Ewan Dray",
                "Garr Holm",
                "Imke Dunmore",
            ],
        );
        stranger_put(
            world,
            "Aldous Penn",
            ARMS_REEVE,
            ARMS_TRESTLE + DVec3::Z * 2.0,
        );
        stranger_put(world, "Corran Pike", ARMS_CORRAN_FROM, ARMS_ME);
        stranger_put(world, "Imke Dunmore", ARMS_IMKE_AWAY, FAIR_GATE);
        stranger_put(world, "Ewan Dray", ARMS_EWAN, ARMS_ME);
        fence_put_player(world, ARMS_ME, ARMS_EWAN);
        arms_player_gear(world);
        let file = if case_before(world) {
            "dialogue/shared/talk.yarn"
        } else {
            ARMS_YARN
        };
        crate::story::open(world, file);
        let _ = call_api(world, "story.arms", json!({"act": "quiet", "quiet": false}));
    }
    case_show(world, None)
}

/// The market from the open yard: the player, the carter passing, the watch coming across the
/// yard, the trestle and the cross behind.
fn arms_market_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(4.9, 1.95, 7.6), DVec3::new(4.1, 0.8, 1.7))
}

/// A quarter of an hour on (once), the player still armed.
fn arms_quarter_hour(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let h = world
            .get_resource::<engine::world::GameClock>()
            .map_or(9.0, |c| c.hour());
        purge_pass_to(world, h + 0.3);
    }
    case_mark(world)
}

/// The arms gone to the reeve: off the player, onto the trestle.
fn arms_to_trestle(world: &mut World) -> bool {
    arms_player_gear(world);
    arms_laid(world, Some(ARMS_TRESTLE + DVec3::Y * ARMS_TRESTLE_TOP));
    stranger_put(
        world,
        "Ewan Dray",
        FAIR_GATE + DVec3::new(-0.8, 0.0, 1.4),
        FAIR_CROSS,
    );
    case_mark(world)
}

/// The book: the talk over, the Story tab on this round's panel (before it, the talk's).
fn arms_book(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let panel = if case_before(world) {
        "conversation"
    } else {
        "arms"
    };
    case_show(world, Some(panel))
}

/// The summons (once): the clock to a little after eleven; the reeve, the watch and the host
/// who never warned walk to the court; the player there.
fn arms_summons(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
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
    arms_court_places(world);
    case_show(world, None)
}

/// The court's folk where they stand (SHOT-ONLY: their walks skipped): the reeve behind the
/// trestle, the watch at its west end, the host at its east, the player facing them.
fn arms_court_places(world: &mut World) {
    let at = ARMS_TRESTLE + DVec3::new(0.0, 0.0, 1.2);
    stranger_put(world, "Aldous Penn", ARMS_REEVE, ARMS_AT_COURT);
    stranger_put(world, "Corran Pike", ARMS_COURT_WATCH, at);
    stranger_put(world, "Imke Dunmore", ARMS_COURT_HOST, ARMS_REEVE);
    for who in ["Aldous Penn", "Corran Pike", "Imke Dunmore"] {
        if let Some(e) = named_entity(world, who) {
            let _ = call_api(
                world,
                "npc.errand",
                json!({"who": e.to_bits(), "off": true}),
            );
        }
    }
    fence_put_player(world, ARMS_AT_COURT, ARMS_REEVE);
}

/// Noon (once): the court sits.
fn arms_noon(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        purge_pass_to(world, 12.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    arms_court_places(world);
    case_show(world, None)
}

/// The court from the open yard: the reeve behind the trestle with the arms on it, the watch
/// and the host either side, the player at the right.
fn arms_court_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(9.1, 2.25, 3.7), DVec3::new(6.3, 0.8, -0.6))
}

/// The arms gone to the reeve: the player bare of them, the watch by them, the trestle with
/// the sword and the mail on it and the reeve behind it.
fn arms_seized_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(8.0, 2.05, 5.3), DVec3::new(5.2, 0.8, 0.7))
}

/// The arms handed back at the court: off the trestle, on the player again.
fn arms_handed_back(world: &mut World) -> bool {
    arms_laid(world, None);
    arms_player_gear(world)
}

/// The next morning (once): the clock to half past seven, a night at Halfbell counted; Imke at
/// their door with their bar behind them, the player setting out past them, armed.
fn arms_host_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
            for l in &mut barks.lines {
                l.age = l.secs;
            }
        }
        let day = (purge_clock(world) / 24.0).floor();
        purge_pass_until(world, (day + 1.0) * 24.0 + 7.5);
        stranger_put(
            world,
            "Aldous Penn",
            ARMS_REEVE,
            ARMS_TRESTLE + DVec3::Z * 2.0,
        );
        stranger_put(world, "Corran Pike", STRANGER_CORRAN, LAW_CELL);
        stranger_put(world, "Imke Dunmore", ARMS_IMKE_AWAY, FAIR_GATE);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    // The night counted once the clock has jumped (it lands the frame after the pass).
    static LODGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !LODGED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(
            world,
            "story.arms",
            json!({"act": "lodge", "host": "Imke Dunmore"}),
        );
        stranger_put(world, "Imke Dunmore", ARMS_IMKE, ARMS_BY_IMKE);
        fence_put_player(world, ARMS_BY_IMKE, ARMS_IMKE);
    }
    case_show(world, None)
}

/// The player and whoever they are talking to (else Imke), side on.
fn arms_talk_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let who = call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["current"]["owner"].as_str().map(str::to_string))
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| "Imke Dunmore".into());
    let q = bones_at(world, &who).unwrap_or(ARMS_IMKE);
    bones_pair(p, q)
}

/// The player and Imke at their door, side on, their bar behind them.
fn arms_host_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Imke Dunmore").unwrap_or(ARMS_IMKE);
    bones_pair(p, q)
}

/// The arms left behind the bar.
fn arms_to_bar(world: &mut World) -> bool {
    arms_player_gear(world);
    arms_laid(world, Some(ARMS_BAR + DVec3::Y * ARMS_BAR_TOP));
    true
}

/// The view's morning (once): the clock to twenty to eight, the player back at Imke's for
/// their arms.
fn arms_view_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        let day = (purge_clock(world) / 24.0).floor();
        purge_pass_until(world, (day + 1.0) * 24.0 + 7.65);
        stranger_put(world, "Imke Dunmore", ARMS_IMKE, ARMS_BY_IMKE);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    arms_talk(world, "Imke Dunmore", ARMS_BY_IMKE)
}

/// The arms taken back from behind the bar.
fn arms_from_bar(world: &mut World) -> bool {
    arms_laid(world, None);
    arms_player_gear(world)
}

/// Ten o'clock (once): the view's hour; the constable calls it (the story's view step) and the
/// households come to the cross with their arms.
fn arms_view_hour(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 10.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, None)
}

/// Everyone in their places for the view (SHOT-ONLY: their walks to the cross skipped): the
/// constable and the reeve before the cross, the households in a row facing them with what
/// they keep, the player at the row's east end.
fn arms_view_row(world: &mut World) -> bool {
    let keep: Vec<&str> = ARMS_ROW
        .iter()
        .copied()
        .chain(["Corran Pike", "Aldous Penn"])
        .collect();
    wounds_clear(world, &keep);
    let mid = DVec3::new(4.8, 0.0, ARMS_ROW_Z);
    stranger_put(world, "Corran Pike", ARMS_CONSTABLE, mid);
    stranger_put(world, "Aldous Penn", ARMS_VIEW_REEVE, mid);
    for (i, who) in ARMS_ROW.iter().enumerate() {
        let at = DVec3::new(ARMS_ROW_X[i], 0.0, ARMS_ROW_Z);
        stranger_put(world, who, at, at - DVec3::Z);
    }
    for who in keep {
        if let Some(e) = named_entity(world, who) {
            let _ = call_api(
                world,
                "npc.errand",
                json!({"who": e.to_bits(), "off": true}),
            );
        }
    }
    let me = DVec3::new(ARMS_ROW_X[7], 0.6, ARMS_ROW_Z);
    fence_put_player(world, me, me - DVec3::Z);
    arms_household_gear(world, true);
    case_mark(world)
}

/// The constable's count of the households (the story's step does it in a little while
/// anyway).
fn arms_view_go(world: &mut World) -> bool {
    let viewed = arms_state(world)["views"]
        .as_array()
        .and_then(|v| v.last().cloned())
        .is_some_and(|v| v["viewed"] == true);
    if !viewed {
        let _ = call_api(world, "story.arms", json!({"act": "view_households"}));
    }
    case_mark(world)
}

/// The view from the yard's south-east: the row with what they keep, the constable and the
/// reeve before the cross facing them.
fn arms_view_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(9.4, 3.3, 6.4), DVec3::new(4.6, 0.75, 1.3))
}

/// The player shown to the constable, closer.
fn arms_view_me(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Corran Pike").unwrap_or(ARMS_CONSTABLE);
    let mid = DVec3::new((p.x + q.x) * 0.5, 0.0, (p.z + q.z) * 0.5);
    (
        mid + DVec3::new(3.6, 1.9, 3.4),
        mid + DVec3::new(-0.2, 0.8, -0.1),
    )
}

/// The evening (once): half past four, the market closed; the view's folk gone home, their
/// arms put away, the reeve back at their trestle; the player, in a wool cloak off Wenna Kell's
/// peg, stops before them in the open yard.
fn arms_evening(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
            for l in &mut barks.lines {
                l.age = l.secs;
            }
        }
        arms_household_gear(world, false);
        wounds_clear(world, &["Wenna Kell", "Corran Pike", "Aldous Penn"]);
        stranger_put(world, "Corran Pike", STRANGER_CORRAN, LAW_CELL);
        stranger_put(world, "Aldous Penn", ARMS_EVENING_REEVE, ARMS_TRESTLE);
        purge_pass_to(world, 16.6);
        stranger_put(world, "Wenna Kell", ARMS_WENNA, ARMS_BY_WENNA);
        arms_put_on_cloak(world);
        fence_put_player(world, ARMS_BY_WENNA, ARMS_WENNA);
        arms_player_gear(world);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, None)
}

/// The player and Wenna from the yard's south side (the cloak on the player seen whole).
fn arms_wenna_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Wenna Kell").unwrap_or(ARMS_WENNA);
    let mid = DVec3::new((p.x + q.x) * 0.5, 0.0, (p.z + q.z) * 0.5);
    (
        mid + DVec3::new(0.1, 1.6, 3.7),
        mid + DVec3::new(0.0, 0.85, -0.2),
    )
}

/// The cloak taken back (it left the stand-in's stacks with Wenna's cry; drawn a moment later,
/// so their cry is filmed with it still on the player's back): off the player, folded over
/// Wenna's forearm on the side towards the player and the camera.
fn arms_cloak_back(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return true;
    }
    arms_player_gear(world);
    arms_despawn(world, "Wenna's cloak");
    let Some(q) = bones_at(world, "Wenna Kell") else {
        return true;
    };
    let fold = DVec3::new(q.x - 0.34, 0.86, q.z + 0.2);
    for (what, at, size) in [
        ("fold", fold, [0.24f32, 0.1, 0.34]),
        (
            "hem",
            fold + DVec3::new(-0.1, -0.2, 0.0),
            [0.05, 0.36, 0.32],
        ),
    ] {
        arms_part(
            world,
            None,
            format!("Wenna's cloak (taken back) {what}"),
            Shape::Cuboid { size },
            ARMS_CLOAK,
            at,
            Quat::IDENTITY,
            Vec3::ONE,
        );
    }
    true
}

/// `editor --headless --size 2560x1440 --shots <dir> --script arms`: round 65, armed in the
/// market, what folk notice and the view of arms, in the law shots' market yard (SHOT-ONLY:
/// the reeve's trestle by the cross, Imke Dunmore's bar at Halfbell's door, stand-ins for the
/// households the yard has no one for, and the arms as props). The first market morning the
/// player stands south of the cross with a sword out and a battered mail shirt on (SHOT-ONLY:
/// the RPG's belongings as a stand-in): Ewan Dray, passing, tells them to put it away, and the
/// watch comes from the gate and warns them once; a quarter hour on, still armed, the watch
/// has the arms off them to the reeve. At the noon court the reeve asks Imke, whose roof they
/// slept under, whether Imke told them to leave their arms at the bar; Imke didn't, and is in
/// mercy two chits; the player pays a fifth of what the arms are worth and has them back
/// (Northampton, 1328; London, 1353). The next morning Imke warns them as they set out and
/// keeps the arms behind their bar. The day after, the player takes them back for the view of
/// arms (Winchester, 1285): the constable calls the households to the cross and views what
/// each keeps (Orm Saddler's spear rusted through, a default), then the player's by their
/// worth, and the battered mail is a default. That evening, in a wool cloak taken off Wenna
/// Kell's peg, the player stops before Wenna: Wenna knows it, takes it back and lays the charge. `arms_before`: the same yard
/// and steps, the story as it was.
pub fn arms_shots(dir: String, before: bool) -> ShotScript {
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
            arms_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 8.9;
        // Days 31 to 33: the view of arms falls on the 33rd (every fourth week, its fifth day).
        let day = 31u64;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 82.0 - day as f64,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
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
        let _ = call_api(
            world,
            "story.wounds",
            json!({"act": "quiet", "quiet": true}),
        );
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "at", "square": at(FAIR_CROSS), "court": at(WOUNDS_COURT),
                   "hold": at(WOUNDS_HELD)}),
            json!({"act": "lodge", "host": "Imke Dunmore"}),
        ] {
            let _ = call_api(world, "story.arms", args);
        }
        fence_put_player(world, ARMS_ME + DVec3::new(1.5, 0.0, 1.5), ARMS_EWAN);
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
        arms_before_moments()
    } else {
        arms_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(5.6, 2.1, 8.2), ARMS_ME),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..6400 {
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

/// The arms shots' moments (round 65).
fn arms_moments() -> Vec<LiveMoment> {
    vec![
        // The first market morning: armed south of the cross.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && arms_market(w),
            camera: arms_market_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_00_put_that_sword_away",
            when: |w| {
                arms_barked(
                    w,
                    &["Put that arming sword away", "What's the arming sword for"],
                ) || case_since(w) > 30.0
            },
            camera: arms_market_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["You there. No one goes armed"]) && case_mark(w))
                    || case_since(w) > 45.0
            },
            camera: arms_market_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_01_no_one_goes_armed",
            when: |w| case_since(w) > 1.4,
            camera: arms_market_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && arms_quarter_hour(w),
            camera: arms_market_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["I told you. Hand it here", "Warned you, didn't I"])
                    && arms_to_trestle(w))
                    || case_since(w) > 20.0
            },
            camera: arms_market_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_02_to_the_reeve",
            when: |w| case_since(w) > 0.4,
            camera: arms_seized_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && arms_book(w),
            camera: arms_seized_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_03_the_watch_and_the_reeve",
            when: |w| case_since(w) > 2.0,
            camera: arms_seized_view,
            layout: story_layout,
        },
        // The noon court.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && arms_summons(w),
            camera: arms_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 9.0 && arms_noon(w),
            camera: arms_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_04_against_the_peace",
            when: |w| (arms_barked(w, &["The watch took"]) && case_mark(w)) || case_since(w) > 12.0,
            camera: arms_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_05_did_you_tell_them",
            when: |w| {
                (arms_barked(w, &["I... no.", "I meant to."]) && case_mark(w))
                    || case_since(w) > 14.0
            },
            camera: arms_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_06_a_host_tells_their_guest",
            when: |w| {
                (arms_barked(w, &["Then you're in mercy too"]) && case_mark(w))
                    || case_since(w) > 10.0
            },
            camera: arms_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Paid. Here", "That's settled."]) && arms_handed_back(w))
                    || case_since(w) > 16.0
            },
            camera: arms_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_07_a_fifth_of_their_worth",
            when: |w| case_since(w) > 0.3,
            camera: arms_court_view,
            layout: story_layout,
        },
        // The next morning: the host's word.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && arms_host_morning(w),
            camera: arms_host_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_08_leave_it_here_with_me",
            when: |w| {
                (arms_barked(w, &["Market day. Leave", "You'll want to leave"]) && case_mark(w))
                    || case_since(w) > 25.0
            },
            camera: arms_host_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && arms_talk(w, "Imke Dunmore", ARMS_BY_IMKE),
            camera: arms_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Keep my arms for me.", None))
                    || case_since(w) > 25.0
            },
            camera: arms_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| stranger_said(w, "Behind the bar", 14.0) && arms_to_bar(w),
            camera: arms_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_09_behind_the_bar",
            when: |w| case_since(w) > 0.5,
            camera: arms_talk_view,
            layout: story_layout,
        },
        // The view's morning: the arms back from behind the bar.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && arms_view_morning(w),
            camera: arms_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I'll have my arms back.", None))
                    || case_since(w) > 25.0
            },
            camera: arms_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| stranger_said(w, "Here: your", 14.0) && arms_from_bar(w),
            camera: arms_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_10_as_you_left_it",
            when: |w| case_since(w) > 0.5,
            camera: arms_talk_view,
            layout: story_layout,
        },
        // Ten o'clock: the view of arms.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && arms_view_hour(w),
            camera: arms_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 0.5 && arms_view_row(w),
            camera: arms_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_11_the_view_of_arms",
            when: |w| {
                (arms_barked(w, &["The view of arms!"]) && case_mark(w)) || case_since(w) > 10.0
            },
            camera: arms_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && arms_view_go(w),
            camera: arms_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_12_rusted_through",
            when: |w| {
                (arms_barked(w, &["And the spear's head rusted through"]) && case_mark(w))
                    || case_since(w) > 90.0
            },
            camera: arms_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_13_by_your_worth",
            when: |w| {
                (arms_barked(w, &["Next, the stranger."]) && case_mark(w)) || case_since(w) > 40.0
            },
            camera: arms_view_me,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_14_thats_a_default",
            when: |w| {
                (arms_barked(w, &["But a battered mail shirt"]) && case_mark(w))
                    || case_since(w) > 16.0
            },
            camera: arms_view_me,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                ((arms_barked(w, &["That's the view."]) && case_mark(w)) || case_since(w) > 20.0)
                    && arms_book(w)
            },
            camera: arms_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_15_the_view_roll",
            when: |w| case_since(w) > 2.0,
            camera: arms_view_view,
            layout: story_layout,
        },
        // The evening: Wenna's cloak.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && arms_evening(w),
            camera: arms_wenna_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["That's my wool cloak!"]) && case_mark(w)) || case_since(w) > 40.0
            },
            camera: arms_wenna_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_16_thats_my_cloak",
            when: |w| case_since(w) > 0.3,
            camera: arms_wenna_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && arms_cloak_back(w) && arms_book(w),
            camera: arms_wenna_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65_17_what_folk_noticed",
            when: |w| case_since(w) > 2.0,
            camera: arms_wenna_view,
            layout: story_layout,
        },
    ]
}

/// Before this round: the same mornings, noon, view day and evening, the story as it was
/// (nobody remarks on the sword, no watch, no court, Imke says nothing of arms, no view, Wenna
/// doesn't know their cloak).
fn arms_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && arms_market(w),
            camera: arms_market_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 24.0 && arms_quarter_hour(w),
            camera: arms_market_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65b_00_armed_and_nobody_minds",
            when: |w| case_since(w) > 8.0,
            camera: arms_market_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && arms_summons(w),
            camera: arms_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 6.0 && arms_noon(w),
            camera: arms_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65b_01_noon_and_no_court",
            when: |w| case_since(w) > 10.0,
            camera: arms_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && arms_host_morning(w),
            camera: arms_host_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 8.0 && arms_talk(w, "Imke Dunmore", ARMS_BY_IMKE),
            camera: arms_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65b_02_the_host_says_nothing",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: arms_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && arms_view_hour(w),
            camera: arms_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65b_03_the_view_day_and_nobody_comes",
            when: |w| case_since(w) > 12.0,
            camera: arms_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && arms_evening(w),
            camera: arms_wenna_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r65b_04_wenna_knows_nothing",
            when: |w| case_since(w) > 14.0,
            camera: arms_wenna_view,
            layout: story_layout,
        },
    ]
}

// ---------------------------------------------------------------------------------- round 66

const OFFICES_YARN: &str = "dialogue/shared/offices.yarn";
/// The view of frankpledge before the reeve's trestle: the chief pledges in a front row facing
/// them, their households behind them, the player at the front row's east end.
const OFFICES_FRONT_Z: f64 = 1.05;
const OFFICES_BACK_Z: f64 = 2.2;
const OFFICES_FRONT: [(&str, f64); 3] =
    [("Ostrow", 4.5), ("Garr Holm", 5.7), ("Imke Dunmore", 6.9)];
const OFFICES_BACK: [(&str, f64); 4] = [
    ("Perrin Dace", 4.1),
    ("Edda Brand", 5.2),
    ("Orm Saddler", 6.3),
    ("Wenna Kell", 7.4),
];
const OFFICES_ME_X: f64 = 8.1;
/// Wenna Kell before their door with their ale-stake out (SHOT-ONLY: the yard has no tavern), their
/// barrel and quart beside them.
const OFFICES_WENNA: DVec3 = DVec3::new(2.75, 0.0, 3.45);
const OFFICES_WENNA_BARREL: DVec3 = DVec3::new(2.1, 0.0, 3.0);
const OFFICES_WENNA_STAKE: DVec3 = DVec3::new(1.55, 0.0, 2.5);
const OFFICES_BY_WENNA: DVec3 = DVec3::new(3.85, 0.6, 4.2);
/// Gerda Lowe at their own door across the yard, their ale-wisp out.
const OFFICES_GERDA: DVec3 = DVec3::new(7.7, 0.0, 4.55);
const OFFICES_GERDA_BARREL: DVec3 = DVec3::new(8.35, 0.0, 4.2);
const OFFICES_GERDA_STAKE: DVec3 = DVec3::new(8.85, 0.0, 3.7);
const OFFICES_BY_GERDA: DVec3 = DVec3::new(6.65, 0.6, 5.3);
/// Ostrow passing the player in the yard.
const OFFICES_OSTROW_PASS: DVec3 = DVec3::new(5.0, 0.0, 3.4);
const OFFICES_ME_PASS: DVec3 = DVec3::new(4.0, 0.6, 4.0);
const OFFICES_GREEN: u32 = 0x4f6b2e;
const OFFICES_STRAW: u32 = 0xc8a85a;
/// Stand-ins for the brewers the yard has no one for (Gerda Lowe is the word shots'): name,
/// talk tag, colour.
const OFFICES_FOLK: [(&str, &str, u32); 1] = [("Maddy Croft", "cook", 0xb07a4a)];

/// Who the player is talking with in the offices shots (for the camera).
#[derive(Resource, Default)]
struct OfficesShot {
    with: String,
}

/// The brewers the yard lacks (talkers with stand-in bodies), parked off-shot.
fn offices_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in OFFICES_FOLK.iter().enumerate() {
        let feet = DVec3::new(110.0 + 2.0 * i as f64, 0.0, 70.0);
        let e = editor::spawn_with(
            world,
            editor,
            (*name).into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet),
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
                StandardMaterial::hex(*hex),
            ),
            ChildOf(e),
        ));
    }
}

/// An ale-stake (SHOT-ONLY): a post with a pole leaning out over the street from it and a bush
/// of green (Methley, 1465) or a wisp of straw at its end; a barrel by it with the brewer's
/// quart on it, a dab of pitch on its side if sealed.
fn offices_stake(
    world: &mut World,
    tag: &str,
    stake: DVec3,
    barrel: DVec3,
    wisp: bool,
    sealed: bool,
) {
    let lean = Quat::from_rotation_z(-0.62) * Quat::from_rotation_x(0.35);
    let tip = stake + DVec3::new(0.0, 2.05, 0.0) + (lean * Vec3::Y).as_dvec3() * 1.1;
    let mut parts: Vec<(String, Shape, u32, DVec3, Quat, Vec3)> = vec![
        (
            "post".into(),
            Shape::Cylinder {
                radius: 0.055,
                height: 2.1,
                segments: 0,
            },
            ARMS_WOOD,
            stake + DVec3::Y * 1.05,
            Quat::IDENTITY,
            Vec3::ONE,
        ),
        (
            "pole".into(),
            Shape::Cylinder {
                radius: 0.032,
                height: 2.2,
                segments: 0,
            },
            ARMS_WOOD,
            stake + DVec3::new(0.0, 2.05, 0.0) + (lean * Vec3::Y).as_dvec3() * 0.55,
            lean,
            Vec3::ONE,
        ),
        (
            "barrel".into(),
            Shape::Cylinder {
                radius: 0.27,
                height: 0.72,
                segments: 0,
            },
            0x7a5634,
            barrel + DVec3::Y * 0.36,
            Quat::IDENTITY,
            Vec3::ONE,
        ),
        (
            "quart".into(),
            Shape::Cylinder {
                radius: 0.062,
                height: 0.17,
                segments: 0,
            },
            0x9a7a52,
            barrel + DVec3::new(0.05, 0.72 + 0.085, 0.08),
            Quat::IDENTITY,
            Vec3::ONE,
        ),
    ];
    for (i, y) in [0.14, 0.58].iter().enumerate() {
        parts.push((
            format!("hoop {i}"),
            Shape::Cylinder {
                radius: 0.278,
                height: 0.035,
                segments: 0,
            },
            0x3a3632,
            barrel + DVec3::Y * *y,
            Quat::IDENTITY,
            Vec3::ONE,
        ));
    }
    if wisp {
        parts.push((
            "wisp".into(),
            Shape::Cylinder {
                radius: 0.13,
                height: 0.42,
                segments: 0,
            },
            OFFICES_STRAW,
            tip - DVec3::Y * 0.18,
            Quat::IDENTITY,
            Vec3::new(1.0, 1.0, 0.8),
        ));
    } else {
        for (i, d) in [
            DVec3::new(0.0, -0.1, 0.0),
            DVec3::new(0.16, -0.22, 0.05),
            DVec3::new(-0.12, -0.24, -0.08),
            DVec3::new(0.03, -0.36, 0.1),
        ]
        .iter()
        .enumerate()
        {
            parts.push((
                format!("bush {i}"),
                Shape::Sphere {
                    radius: 0.2 - 0.02 * i as f32,
                    segments: 0,
                },
                if i % 2 == 0 { OFFICES_GREEN } else { 0x5d7a34 },
                tip + *d,
                Quat::IDENTITY,
                Vec3::ONE,
            ));
        }
    }
    if sealed {
        parts.push((
            "seal".into(),
            Shape::Sphere {
                radius: 0.028,
                segments: 0,
            },
            0x6a1a14,
            barrel + DVec3::new(0.05, 0.72 + 0.1, 0.08 + 0.06),
            Quat::IDENTITY,
            Vec3::new(1.0, 1.0, 0.4),
        ));
    }
    for (what, shape, hex, at, rot, scale) in parts {
        arms_part(
            world,
            None,
            format!("{tag} {what}"),
            shape,
            hex,
            at,
            rot,
            scale,
        );
    }
}

/// The player's right hand raised for the oath (SHOT-ONLY), or put down.
fn offices_hand(world: &mut World, up: bool) -> bool {
    arms_despawn(world, "Oath hand");
    if !up {
        return true;
    }
    let Some(me) = engine_script::quest_world::player(world) else {
        return true;
    };
    let tilt = Quat::from_rotation_z(-0.16);
    for (what, shape, at, rot, hex) in [
        (
            "arm",
            Shape::Cylinder {
                radius: 0.06,
                height: 0.62,
                segments: 0,
            },
            DVec3::new(0.36, 0.62, -0.02),
            tilt,
            0x46607e,
        ),
        (
            "hand",
            Shape::Sphere {
                radius: 0.075,
                segments: 0,
            },
            DVec3::new(0.41, 0.97, -0.03),
            Quat::IDENTITY,
            0xd8a47c,
        ),
    ] {
        arms_part(
            world,
            Some(me),
            format!("Oath hand {what}"),
            shape,
            hex,
            at,
            rot,
            Vec3::ONE,
        );
    }
    true
}

fn offices_state(world: &mut World) -> Value {
    call_api(world, "story.offices", json!({})).unwrap_or_default()
}

/// The offices shots' talk with `who`, the player put at `me` before them; the Story tab on
/// offices.yarn (before this round, the shared talk).
fn offices_talk(world: &mut World, who: &str, me: DVec3) -> bool {
    let Some(at) = bones_at(world, who) else {
        return false;
    };
    let _ = call_api(world, "story.stop", json!({}));
    fence_put_player(world, me, at);
    let file = if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        OFFICES_YARN
    };
    fence_talk(world, who, file);
    world.resource_mut::<OfficesShot>().with = who.into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Barks said over heads gone (a jump's old lines).
fn offices_hush(world: &mut World) {
    if let Some(mut barks) = world.get_resource_mut::<engine_script::story::StoryBarks>() {
        for l in &mut barks.lines {
            l.age = l.secs;
        }
    }
}

/// Everyone in their places for the view of frankpledge (SHOT-ONLY: their walks to the cross
/// skipped), their errands off.
fn offices_row(world: &mut World) {
    let mut keep: Vec<&str> = vec!["Aldous Penn"];
    keep.extend(OFFICES_FRONT.iter().map(|x| x.0));
    keep.extend(OFFICES_BACK.iter().map(|x| x.0));
    wounds_clear(world, &keep);
    let mid = DVec3::new(6.3, 0.0, OFFICES_FRONT_Z);
    stranger_put(world, "Aldous Penn", ARMS_REEVE, mid);
    for (who, x) in OFFICES_FRONT {
        let at = DVec3::new(x, 0.0, OFFICES_FRONT_Z);
        stranger_put(world, who, at, ARMS_REEVE);
    }
    for (who, x) in OFFICES_BACK {
        let at = DVec3::new(x, 0.0, OFFICES_BACK_Z);
        stranger_put(world, who, at, ARMS_REEVE);
    }
    offices_keep(world, &keep);
    let me = DVec3::new(OFFICES_ME_X, 0.6, OFFICES_FRONT_Z);
    fence_put_player(world, me, ARMS_REEVE + DVec3::Y * 0.6);
}

/// The view day (once): a little before one, the noon court done; the tithings before the
/// trestle, the player at the end of the row. The story's offices go from now; the clock on
/// to five past one, when the view of frankpledge sits.
fn offices_view_day(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_row(world);
        let file = if case_before(world) {
            "dialogue/shared/talk.yarn"
        } else {
            OFFICES_YARN
        };
        crate::story::open(world, file);
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "quiet", "quiet": false}),
        );
        purge_pass_to(world, 13.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    offices_row(world);
    case_show(world, None)
}

/// The reeve has the tithings answer (the story's step does it in a little while anyway).
fn offices_tithings(world: &mut World) -> bool {
    let gathered = offices_state(world)["leets"]
        .as_array()
        .and_then(|l| l.last().cloned())
        .is_some_and(|l| l["gathered"] == true);
    if !gathered {
        let _ = call_api(world, "story.offices", json!({"act": "tithings"}));
    }
    case_mark(world)
}

/// The view from the yard's south-east: the reeve behind their trestle, the chief pledges in a
/// row before them and their households behind, the player at the end.
fn offices_view_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(10.6, 3.0, 6.6), DVec3::new(6.2, 0.75, 0.8))
}

/// Closer: `who` in the row and the reeve, from high enough to see over the households'
/// heads behind.
fn offices_speaker_view(world: &mut World, who: &str) -> (DVec3, DVec3) {
    let p = bones_at(world, who).unwrap_or(DVec3::new(5.7, 0.0, OFFICES_FRONT_Z));
    let q = bones_at(world, "Aldous Penn").unwrap_or(ARMS_REEVE);
    let mid = DVec3::new((p.x + q.x) * 0.5, 0.0, (p.z + q.z) * 0.5);
    (
        mid + DVec3::new(3.4, 3.0, 3.6),
        mid + DVec3::new(-0.2, 0.6, 0.0),
    )
}

fn offices_garr_view(world: &mut World) -> (DVec3, DVec3) {
    offices_speaker_view(world, "Garr Holm")
}

/// The player, Imke beside them, and the reeve.
fn offices_oath_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Aldous Penn").unwrap_or(ARMS_REEVE);
    let mid = DVec3::new((p.x + q.x) * 0.5, 0.0, (p.z + q.z) * 0.5);
    (
        mid + DVec3::new(2.7, 2.7, 3.5),
        mid + DVec3::new(-0.5, 0.65, 0.2),
    )
}

/// The reeve's talk at the trestle: the player before them.
fn offices_to_reeve(world: &mut World) -> bool {
    let me = DVec3::new(6.5, 0.6, 0.35);
    offices_talk(world, "Aldous Penn", me)
}

fn offices_talk_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let who = world
        .get_resource::<OfficesShot>()
        .map(|s| s.with.clone())
        .filter(|w| !w.is_empty())
        .unwrap_or_else(|| "Aldous Penn".into());
    let q = bones_at(world, &who).unwrap_or(ARMS_REEVE);
    if who == "Aldous Penn" {
        // At the trestle with the row behind: from the east, along the gap between them.
        let mid = DVec3::new((p.x + q.x) * 0.5, 0.0, (p.z + q.z) * 0.5);
        return (
            mid + DVec3::new(3.2, 2.3, 1.7),
            mid + DVec3::new(-0.3, 0.75, 0.0),
        );
    }
    bones_pair(p, q)
}

/// `who` kept where put (their errands off).
fn offices_keep(world: &mut World, who: &[&str]) {
    for w in who {
        if let Some(e) = named_entity(world, w) {
            let _ = call_api(
                world,
                "npc.errand",
                json!({"who": e.to_bits(), "off": true}),
            );
        }
    }
}

/// The talk at the trestle over: the reeve closes the view (the story would once the talk
/// ended; asked now).
fn offices_close_view(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    let _ = call_api(world, "story.offices", json!({"act": "end"}));
    case_mark(world)
}

/// The view over, the folk home (SHOT-ONLY: the walks skipped).
fn offices_view_over(world: &mut World) {
    offices_hush(world);
    let _ = call_api(world, "story.stop", json!({}));
    let _ = call_api(
        world,
        "story.offices",
        json!({"act": "quiet", "quiet": true}),
    );
    offices_hand(world, false);
}

/// Wenna's brew day (once): the view over, three days on at a quarter past nine; Wenna before
/// their door with the ale-stake out, the player coming across the yard. Their ale is up
/// (SHOT-ONLY: thin, the quart not sealed, as the story's roll could have it).
fn offices_wenna_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_view_over(world);
        let day = (purge_clock(world) / 24.0).floor();
        purge_pass_until(world, (day + 3.0) * 24.0 + 9.25);
        wounds_clear(world, &["Wenna Kell", "Aldous Penn"]);
        stranger_put(
            world,
            "Aldous Penn",
            ARMS_REEVE,
            ARMS_TRESTLE + DVec3::Z * 2.0,
        );
        stranger_put(world, "Wenna Kell", OFFICES_WENNA, OFFICES_BY_WENNA);
        offices_keep(world, &["Wenna Kell", "Aldous Penn"]);
        offices_stake(
            world,
            "Wenna's ale-stake",
            OFFICES_WENNA_STAKE,
            OFFICES_WENNA_BARREL,
            false,
            false,
        );
        fence_put_player(
            world,
            OFFICES_BY_WENNA + DVec3::new(1.4, 0.0, 1.0),
            OFFICES_WENNA,
        );
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    // The clock landed: their ale goes up now.
    static UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !UP.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "brew", "who": "Wenna Kell", "quality": "thin", "sealed": false}),
        );
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "cry", "who": "Wenna Kell"}),
        );
    }
    case_show(world, None)
}

/// Wenna, their stake and barrel, and the player coming, from the yard's south.
fn offices_wenna_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Wenna Kell").unwrap_or(OFFICES_WENNA);
    let mid = DVec3::new((p.x + q.x) * 0.5 - 0.5, 0.0, (p.z + q.z) * 0.5);
    (
        mid + DVec3::new(0.9, 1.7, 3.7),
        mid + DVec3::new(-0.5, 0.95, -0.6),
    )
}

/// Maddy Croft's (once): the next day at nine, behind Halfbell's bar with a thin brew and a
/// gallon to offer; the player before them.
fn offices_maddy_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        let _ = call_api(world, "story.stop", json!({}));
        let day = (purge_clock(world) / 24.0).floor();
        purge_pass_until(world, (day + 1.0) * 24.0 + 9.0);
        wounds_clear(world, &["Maddy Croft", "Aldous Penn", "Wenna Kell"]);
        stranger_put(world, "Maddy Croft", ARMS_IMKE, ARMS_BY_IMKE);
        offices_keep(world, &["Maddy Croft"]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    static UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !UP.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "brew", "who": "Maddy Croft", "quality": "thin", "sealed": true}),
        );
        stranger_settle(world);
        return false;
    }
    if !stranger_settled(world) {
        return false;
    }
    offices_talk(world, "Maddy Croft", ARMS_BY_IMKE)
}

/// Gerda Lowe's (once): three days on at eleven, their ale-wisp out and half their brew sold
/// already; they cry for the taster as the player comes.
fn offices_gerda_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        let _ = call_api(world, "story.stop", json!({}));
        let day = (purge_clock(world) / 24.0).floor();
        purge_pass_until(world, (day + 3.0) * 24.0 + 11.0);
        wounds_clear(world, &["Gerda Lowe", "Aldous Penn", "Wenna Kell"]);
        stranger_put(world, "Gerda Lowe", OFFICES_GERDA, OFFICES_BY_GERDA);
        offices_keep(world, &["Gerda Lowe"]);
        offices_stake(
            world,
            "Gerda's ale-wisp",
            OFFICES_GERDA_STAKE,
            OFFICES_GERDA_BARREL,
            true,
            true,
        );
        fence_put_player(
            world,
            OFFICES_BY_GERDA + DVec3::new(-1.2, 0.0, 0.9),
            OFFICES_GERDA,
        );
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    static UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !UP.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "brew", "who": "Gerda Lowe", "quality": "good", "sealed": true,
                   "early": true}),
        );
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "cry", "who": "Gerda Lowe"}),
        );
    }
    case_show(world, None)
}

fn offices_gerda_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Gerda Lowe").unwrap_or(OFFICES_GERDA);
    let mid = DVec3::new((p.x + q.x) * 0.5 + 0.4, 0.0, (p.z + q.z) * 0.5);
    (
        mid + DVec3::new(-0.5, 1.75, 3.7),
        mid + DVec3::new(0.4, 1.0, -0.6),
    )
}

/// Ostrow passing in the yard greets the taster by the office (the notice the story would
/// give a few minutes on; asked now).
fn offices_greeted(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 15.5);
        wounds_clear(world, &["Ostrow", "Aldous Penn", "Gerda Lowe"]);
        stranger_put(world, "Ostrow", OFFICES_OSTROW_PASS, OFFICES_ME_PASS);
        offices_keep(world, &["Ostrow"]);
        fence_put_player(world, OFFICES_ME_PASS, OFFICES_OSTROW_PASS + DVec3::Y * 0.6);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !SAID.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(
            world,
            "story.arms",
            json!({"act": "notice", "who": "Ostrow", "kind": "Office"}),
        );
    }
    case_show(world, None)
}

fn offices_greet_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Ostrow").unwrap_or(OFFICES_OSTROW_PASS);
    bones_pair(p, q)
}

/// The next view (once): four weeks on from the first, five past one; the tithings in their
/// row again, Gerda and Wenna come to answer, the story's offices going.
fn offices_next_view(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        let _ = call_api(world, "story.stop", json!({}));
        arms_despawn(world, "Wenna's ale-stake");
        arms_despawn(world, "Gerda's ale-wisp");
        let first = offices_state(world)["leets"]
            .as_array()
            .and_then(|l| l.first().cloned())
            .and_then(|l| l["day"].as_f64())
            .unwrap_or(33.0);
        offices_row(world);
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "quiet", "quiet": false}),
        );
        purge_pass_until(world, (first + 28.0) * 24.0 + 13.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    offices_row(world);
    stranger_put(world, "Gerda Lowe", DVec3::new(8.6, 0.0, 2.3), ARMS_REEVE);
    offices_keep(world, &["Gerda Lowe"]);
    case_show(world, None)
}

/// Gerda answering before the reeve, the player by them.
fn offices_gerda_answers_view(world: &mut World) -> (DVec3, DVec3) {
    offices_speaker_view(world, "Gerda Lowe")
}

/// `editor --headless --size 2560x1440 --shots <dir> --script offices`: round 66, titles the
/// Valley gives, in the law shots' market yard (SHOT-ONLY: the reeve's trestle by the cross,
/// Halfbell's bar, stand-ins for the folk and brewers the yard has no one for, ale-stakes and
/// a raised hand as props). On the view day, after the noon court, the reeve holds the view of
/// frankpledge: each chief pledge answers for their tithing (Garr Holm's is a man short), and
/// Imke Dunmore brings the player, received at an earlier court and in no tithing (SHOT-ONLY:
/// the reception as done); they swear with a hand raised and pay the penny, and are of the
/// Valley (the Laws of Henry I). The homage names them ale-taster with Orm Saddler; at the
/// reeve's trestle they say they'll serve (Horstead: pay to be excused, or be amerced).
/// Three days on Wenna Kell's ale-stake is out and they cry for the taster: thin, and their
/// quart not sealed; half the price, and the quart for the court. Maddy Croft offers a gallon
/// to call their thin ale good; the player won't. Gerda Lowe has sold half their brew before the
/// taster came, and says they brew as they like (Wakefield, 1275). Ostrow greets the player
/// as ale-taster. At the next view the player's presentments are read and the brewers amerced
/// (Earls Colne, 1406), Gerda defiant; the office done well. `offices_before`: the same yard
/// and steps, the story as it was.
pub fn offices_shots(dir: String, before: bool) -> ShotScript {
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
            arms_folk(world, editor);
            offices_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 12.75;
        // Day 33: the view of arms' day (every fourth week, its fifth day), and the view of
        // frankpledge after the noon court.
        let day = 33u64;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 84.0 - day as f64,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        // Nothing they'd call arms: a newcomer in their working clothes, thirty chits.
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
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
        // Received at an earlier court, Imke Dunmore answering for them (SHOT-ONLY: R59's
        // reception as done).
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 25.0 * 24.0 + 16.0,
                host_h: 27.0 * 24.0 + 19.0,
                received: true,
                received_h: 28.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        let _ = call_api(
            world,
            "story.stranger",
            json!({"act": "quiet", "quiet": true}),
        );
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.bones", json!({"act": "quiet", "quiet": true}));
        let _ = call_api(world, "story.sick", json!({"act": "quiet", "quiet": true}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        let _ = call_api(
            world,
            "story.wounds",
            json!({"act": "quiet", "quiet": true}),
        );
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "at", "square": at(FAIR_CROSS), "court": at(WOUNDS_COURT),
                   "hold": at(WOUNDS_HELD)}),
        ] {
            let _ = call_api(world, "story.arms", args);
        }
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "quiet", "quiet": true}),
        );
        fence_put_player(world, DVec3::new(OFFICES_ME_X, 0.6, 3.0), ARMS_REEVE);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        offices_before_moments()
    } else {
        offices_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(10.6, 3.0, 6.6), DVec3::new(6.2, 0.75, 0.8)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..6400 {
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

/// The offices shots' moments (round 66).
fn offices_moments() -> Vec<LiveMoment> {
    vec![
        // The view day: the tithings before the trestle; the view of frankpledge called.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && offices_view_day(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["The view of frankpledge!"]) && case_mark(w))
                    || case_since(w) > 30.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_00_the_view_of_frankpledge",
            when: |w| case_since(w) > 1.2,
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && offices_tithings(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["All here but one, reeve"]) && case_mark(w))
                    || case_since(w) > 40.0
            },
            camera: offices_garr_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_01_all_here_but_one",
            when: |w| case_since(w) > 0.8,
            camera: offices_garr_view,
            layout: story_layout,
        },
        // Imke brings the player; the oath.
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Here's one in no tithing yet", "I bring "]) && case_mark(w))
                    || case_since(w) > 40.0
            },
            camera: offices_oath_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_02_ill_have_them_in_mine",
            when: |w| case_since(w) > 0.8,
            camera: offices_oath_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Raise your hand."]) && offices_hand(w, true) && case_mark(w))
                    || case_since(w) > 30.0
            },
            camera: offices_oath_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_03_raise_your_hand",
            when: |w| case_since(w) > 0.8,
            camera: offices_oath_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Sworn."])
                    && offices_hand(w, false)
                    && case_show(w, Some("offices")))
                    || case_since(w) > 30.0
            },
            camera: offices_oath_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_04_of_the_valley",
            when: |w| case_since(w) > 0.8,
            camera: offices_oath_view,
            layout: story_layout,
        },
        // The homage chooses.
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["The homage names the ale-tasters"]) && case_show(w, None))
                    || case_since(w) > 30.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_05_new_folk_get_the_jobs_nobody_wants",
            when: |w| case_since(w) > 1.0,
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && offices_to_reeve(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "About the ale-taster's office", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_06_serve_or_be_excused",
            when: |w| case_options(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'll serve.", None) || case_since(w) > 25.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_07_every_brew_tasted",
            when: |w| stranger_said(w, "Good. Every brew tasted", 14.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && offices_close_view(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["That's the view."]) && case_mark(w)) || case_since(w) > 12.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        // Wenna's ale is up.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && offices_wenna_morning(w),
            camera: offices_wenna_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_08_ales_up_taster",
            when: |w| {
                (arms_barked(w, &["Ale's up! Taster!", "The ale-stake's out!"])
                    && case_since(w) > 1.0)
                    || case_since(w) > 30.0
            },
            camera: offices_wenna_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && offices_talk(w, "Wenna Kell", OFFICES_BY_WENNA),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I'm the ale-taster.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_09_thin_this_time",
            when: |w| case_options(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Thin. Half the price", None) || case_since(w) > 25.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_10_your_quart_not_sealed",
            when: |w| case_options(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_choose(w, "Your quart's not sealed.", None) && case_show(w, Some("offices")))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_11_for_the_court",
            when: |w| stranger_said(w, "Half price!", 14.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // Maddy's gallon.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && offices_maddy_morning(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I'm the ale-taster.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_12_a_gallon_in_it_for_you",
            when: |w| case_options(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Thin. Half the price", None) || case_since(w) > 25.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // Gerda sold before the taster came.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 4.0 && offices_gerda_morning(w),
            camera: offices_gerda_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_13_half_of_its_gone_already",
            when: |w| {
                (arms_barked(w, &["Ale's up, taster! Half of it's gone"]) && case_since(w) > 1.0)
                    || case_since(w) > 30.0
            },
            camera: offices_gerda_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && offices_talk(w, "Gerda Lowe", OFFICES_BY_GERDA),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "I'm the ale-taster.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_options(w) && case_choose(w, "Good ale.", None)) || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_options(w) && case_choose(w, "You sold before I tasted it.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_14_i_brew_as_i_like",
            when: |w| stranger_said(w, "Present what you like.", 14.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // Ostrow greets the taster.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && offices_greeted(w),
            camera: offices_greet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_15_morning_ale_taster",
            when: |w| {
                (arms_barked(
                    w,
                    &[
                        "Good day to you, ale",
                        "The ale-taster",
                        "There's the ale",
                        "Go easy",
                    ],
                ) && case_since(w) > 0.8)
                    || case_since(w) > 25.0
            },
            camera: offices_greet_view,
            layout: story_layout,
        },
        // The next view: the taster's presentments.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && offices_next_view(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                let called = offices_state(w)["leets"]
                    .as_array()
                    .is_some_and(|l| l.len() >= 2);
                (called && case_since(w) > 2.0 && offices_tithings(w)) || case_since(w) > 40.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["The ale-taster presents Gerda Lowe"]) && case_mark(w))
                    || case_since(w) > 90.0
            },
            camera: offices_gerda_answers_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_16_sold_before_the_tasters_came",
            when: |w| case_since(w) > 0.8,
            camera: offices_gerda_answers_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(
                    w,
                    &["And I'll do it again.", "I brew as I like, taster or no"],
                ) && case_mark(w))
                    || case_since(w) > 20.0
            },
            camera: offices_gerda_answers_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_17_taster_or_no_taster",
            when: |w| case_since(w) > 0.8,
            camera: offices_gerda_answers_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(
                    w,
                    &[
                        "The ale-taster has done the office well",
                        "The homage names",
                    ],
                ) && case_show(w, Some("offices")))
                    || case_since(w) > 40.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66_18_the_office_done_well",
            when: |w| case_since(w) > 1.0,
            camera: offices_view_view,
            layout: story_layout,
        },
    ]
}

/// The same days before this round: nobody calls a view of frankpledge, no ale-stake goes out,
/// and nobody greets the player as anything.
fn offices_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && offices_view_day(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66b_00_after_the_noon_court_nothing",
            when: |w| case_since(w) > 14.0,
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && offices_to_reeve(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66b_01_the_reeve_has_no_office_to_give",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && offices_wenna_morning(w),
            camera: offices_wenna_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66b_02_no_ale_up_no_taster",
            when: |w| case_since(w) > 10.0,
            camera: offices_wenna_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && offices_maddy_morning(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66b_03_nothing_to_taste",
            when: |w| standing_greeted(w) && case_since(w) > 3.5,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && offices_greeted(w),
            camera: offices_greet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r66b_04_nobody_knows_them",
            when: |w| case_since(w) > 10.0,
            camera: offices_greet_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------ after the bell (round 67)

const CURFEW_YARN: &str = "dialogue/shared/curfew.yarn";
/// The healer's house (SHOT-ONLY: the yard has no houses): a cottage front on the yard's west
/// side, its door and a shutter with a light behind it on the east face; Una Vell within.
const CURFEW_HOUSE: DVec3 = DVec3::new(0.9, 0.0, 5.0);
const CURFEW_HOUSE_HALF: [f64; 3] = [1.1, 1.15, 1.4];
const CURFEW_HOUSE_R: f64 = 1.5;
/// Under the shutter, ear to it.
const CURFEW_AT_WALL: DVec3 = DVec3::new(2.45, 0.6, 4.4);
/// Where the watch meets the player in the dark yard, and they come from.
const CURFEW_STREET: DVec3 = DVec3::new(7.6, 0.6, 5.4);
const CURFEW_CORRAN_STREET: DVec3 = DVec3::new(6.5, 0.0, 4.5);
/// Corran Pike by the cross with the bell, and the player near enough to hear it cried.
const CURFEW_CORRAN_CROSS: DVec3 = DVec3::new(5.4, 0.0, -0.2);
const CURFEW_LAMP: u32 = 0xffc070;

/// A hanging lantern (SHOT-ONLY): a lit box and its light.
fn curfew_lantern(world: &mut World, name: &str, at: DVec3, lm: f32) {
    if named_entity(world, name).is_some() {
        return;
    }
    world.spawn((
        Name::new(name.to_string()),
        Transform::from_translation(at),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.15, 0.22, 0.15],
            },
            StandardMaterial::hex(CURFEW_LAMP).with_emissive([1.0, 0.66, 0.3], 60.0),
        ),
    ));
    world.spawn((
        Name::new(format!("{name} light")),
        Transform::from_translation(at + DVec3::new(0.0, -0.1, 0.15)),
        engine::render::PointLight {
            color: [1.0, 0.66, 0.34],
            intensity_lm: lm,
            range: 8.0,
            radius: 0.06,
        },
    ));
}

/// A hand lantern carried by `who` ("player" for the player), in their right hand.
fn curfew_hand_lantern(world: &mut World, who: &str) {
    let name = format!("{who}'s hand lantern");
    if named_entity(world, &name).is_some() {
        return;
    }
    let holder = if who == "player" {
        engine_script::quest_world::player(world)
    } else {
        named_entity(world, who)
    };
    let Some(h) = holder else {
        return;
    };
    // The player's origin is about the middle of their body (a lantern hung from their left
    // hand, clear of the body, to be seen from behind too); a stand-in's at its feet.
    let hand = if who == "player" {
        DVec3::new(-0.43, -0.08, -0.05)
    } else {
        DVec3::new(0.3, 0.85, -0.22)
    };
    world.spawn((
        Name::new(name.clone()),
        Transform::from_translation(hand),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.13, 0.19, 0.13],
            },
            StandardMaterial::hex(CURFEW_LAMP).with_emissive([1.0, 0.66, 0.3], 50.0),
        ),
        ChildOf(h),
    ));
    world.spawn((
        Name::new(format!("{name} light")),
        Transform::from_translation(hand + DVec3::new(0.0, 0.0, -0.12)),
        engine::render::PointLight {
            color: [1.0, 0.64, 0.32],
            intensity_lm: 260.0,
            range: 9.0,
            radius: 0.05,
        },
        ChildOf(h),
    ));
}

/// The healer's house front (SHOT-ONLY): limewashed walls, a thatch, a plank door and a shutter
/// with lamplight through its cracks.
fn curfew_house(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "The healer's house").is_some() {
        return;
    }
    let c = CURFEW_HOUSE;
    let [hx, hy, hz] = CURFEW_HOUSE_HALF;
    let wall = StandardMaterial::preset(MaterialPreset::Plaster).with_triplanar_world();
    world.spawn((
        Name::new("The healer's house"),
        Transform::from_translation(c + DVec3::Y * hy),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [(hx * 2.0) as f32, (hy * 2.0) as f32, (hz * 2.0) as f32],
            },
            wall,
        ),
    ));
    let thatch = StandardMaterial::hex(0x9a7a44);
    for side in [-1.0f64, 1.0] {
        world.spawn((
            Name::new("The healer's house thatch"),
            Transform::from_translation(c + DVec3::new(side * hx * 0.5, hy * 2.0 + 0.42, 0.0))
                .with_rotation(Quat::from_rotation_z((side * 0.62) as f32)),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [(hx * 1.35) as f32, 0.22, (hz * 2.0 + 0.4) as f32],
                },
                thatch,
            ),
        ));
    }
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    world.spawn((
        Name::new("The healer's house door"),
        Transform::from_translation(c + DVec3::new(hx + 0.03, 0.95, 0.55)),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.06, 1.9, 0.9],
            },
            wood,
        ),
    ));
    // The shutter, and lamplight in its cracks.
    let sh = c + DVec3::new(hx + 0.04, 1.45, -0.6);
    world.spawn((
        Name::new("The healer's house shutter"),
        Transform::from_translation(sh),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.05, 0.6, 0.62],
            },
            wood,
        ),
    ));
    for dz in [-0.16f64, 0.0, 0.16] {
        world.spawn((
            Name::new("The healer's house shutter crack"),
            Transform::from_translation(sh + DVec3::new(0.03, 0.0, dz)),
            MeshRenderer::new(
                Shape::Cuboid {
                    size: [0.01, 0.56, 0.025],
                },
                StandardMaterial::hex(CURFEW_LAMP).with_emissive([1.0, 0.62, 0.28], 40.0),
            ),
        ));
    }
    world.spawn((
        Name::new("The healer's house shutter light"),
        Transform::from_translation(sh + DVec3::new(0.35, 0.0, 0.0)),
        engine::render::PointLight {
            color: [1.0, 0.62, 0.3],
            intensity_lm: 90.0,
            range: 4.0,
            radius: 0.05,
        },
    ));
}

/// The story's curfew going (or not, by itself), its places the yard's (SHOT-ONLY).
fn curfew_places(world: &mut World, quiet: bool) {
    let at = |v: DVec3| json!([v.x, v.y, v.z]);
    let _ = call_api(
        world,
        "story.curfew",
        json!({"act": "at", "at": at(FAIR_CROSS),
               "taverns": [{"who": "Maddy Croft", "at": at(ARMS_BAR), "radius": 3.0}],
               "eaves": [{"house": "the healer's house", "who": "Una Vell",
                          "at": at(CURFEW_HOUSE), "radius": CURFEW_HOUSE_R}]}),
    );
    let _ = call_api(
        world,
        "story.curfew",
        json!({"act": "quiet", "quiet": quiet}),
    );
}

/// Halfbell's bar, a quarter to nine (once): Maddy Croft behind it, the player at it, the
/// lanterns lit; the curfew's story going from now.
fn curfew_bar(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        wounds_clear(world, &["Maddy Croft", "Corran Pike", "Una Vell"]);
        stranger_put(world, "Maddy Croft", ARMS_IMKE, ARMS_BY_IMKE);
        stranger_put(world, "Corran Pike", CURFEW_CORRAN_CROSS, FAIR_CROSS);
        stranger_put(world, "Una Vell", CURFEW_HOUSE, CURFEW_HOUSE + DVec3::X);
        offices_keep(world, &["Maddy Croft", "Corran Pike", "Una Vell"]);
        fence_put_player(world, ARMS_BY_IMKE, ARMS_IMKE + DVec3::Y * 0.6);
        curfew_lantern(
            world,
            "Lantern over Halfbell's bar",
            ARMS_BAR + DVec3::new(0.0, 2.05, 0.4),
            420.0,
        );
        curfew_lantern(
            world,
            "Lantern on the cross",
            FAIR_CROSS + DVec3::new(0.4, 1.9, 0.3),
            320.0,
        );
        curfew_house(world);
        curfew_hand_lantern(world, "Corran Pike");
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    static GO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !GO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        curfew_places(world, false);
        let file = if case_before(world) {
            "dialogue/shared/talk.yarn"
        } else {
            CURFEW_YARN
        };
        crate::story::open(world, file);
    }
    case_show(world, None)
}

fn curfew_bar_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Maddy Croft").unwrap_or(ARMS_IMKE);
    bones_pair(p, q)
}

/// Nine o'clock (once): the bell.
fn curfew_ring(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        purge_pass_to(world, 21.02);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, Some("curfew"))
}

/// The cross and Corran with the bell, the bar's lantern beyond, from the yard's south-east.
fn curfew_cross_view(world: &mut World) -> (DVec3, DVec3) {
    let q = bones_at(world, "Corran Pike").unwrap_or(CURFEW_CORRAN_CROSS);
    (
        q + DVec3::new(3.6, 2.4, 4.6),
        q + DVec3::new(0.6, 1.0, -0.4),
    )
}

/// A quarter past (once): still at the bar.
fn curfew_told(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        purge_pass_to(world, 21.26);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, Some("curfew"))
}

/// The talk with Maddy at their bar.
fn curfew_to_maddy(world: &mut World) -> bool {
    let Some(at) = bones_at(world, "Maddy Croft") else {
        return false;
    };
    let _ = call_api(world, "story.stop", json!({}));
    fence_put_player(world, ARMS_BY_IMKE, at);
    let file = if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        CURFEW_YARN
    };
    fence_talk(world, "Maddy Croft", file);
    world.resource_mut::<OfficesShot>().with = "Maddy Croft".into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Home through the dark yard (once): half past ten, the player out in the street with no
/// light, Corran on their round with their lantern; they ask who goes there (NPC AI's challenge,
/// written by the shot as its watch would).
fn curfew_street(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 22.45);
        stranger_put(world, "Corran Pike", CURFEW_CORRAN_STREET, CURFEW_STREET);
        fence_put_player(world, CURFEW_STREET, CURFEW_CORRAN_STREET + DVec3::Y * 0.6);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    curfew_challenge(world, true);
    case_show(world, None)
}

/// NPC AI's watchman asks who goes there (SHOT-ONLY: written by the shot); with `dark`, no
/// light on them but the watchman's own (the light the renderer measured on them set so for
/// the question).
fn curfew_challenge(world: &mut World, dark: bool) {
    let me = engine_script::quest_world::player(world);
    let guard = named_entity(world, "Corran Pike");
    let (Some(me), Some(g)) = (me, guard) else {
        return;
    };
    // (Nothing in the editor measures it: under a lux in the dark, a lamp-lit street's with
    // a lantern.)
    let lux = if dark { 0.3 } else { 30.0 };
    world
        .entity_mut(me)
        .insert(engine::world::LightOnBody { lux });
    world.write_message(engine::world::StoryEvent {
        kind: "challenge".into(),
        actor: Some(me),
        target: Some(g),
        item: String::new(),
        place: String::new(),
        amount: 1.0,
    });
    world.resource_mut::<OfficesShot>().with = "Corran Pike".into();
    crate::story::open(world, "dialogue/shared/law.yarn");
}

/// The player and the watchman in the dark yard, the watchman's lantern between them.
fn curfew_street_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Corran Pike").unwrap_or(CURFEW_CORRAN_STREET);
    bones_pair(p, q)
}

/// At the healer's wall (once): ten past eleven, the player still under the healer's shutter, Una
/// within.
fn curfew_eaves(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        let _ = call_api(world, "story.stop", json!({}));
        purge_pass_to(world, 23.15);
        stranger_put(
            world,
            "Corran Pike",
            DVec3::new(70.0, 0.0, 70.0),
            DVec3::new(70.0, 0.0, 71.0),
        );
        stranger_put(world, "Una Vell", CURFEW_HOUSE, CURFEW_HOUSE + DVec3::X);
        fence_put_player(
            world,
            CURFEW_AT_WALL,
            CURFEW_AT_WALL + DVec3::new(-1.0, 0.0, -0.3),
        );
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, Some("curfew"))
}

/// The player at the cottage's shutter, from the yard.
fn curfew_eaves_view(_: &mut World) -> (DVec3, DVec3) {
    (
        CURFEW_AT_WALL + DVec3::new(3.4, 1.7, 2.6),
        CURFEW_AT_WALL + DVec3::new(-0.9, 0.35, -0.25),
    )
}

/// The next night (once): twenty to ten, a hand lantern lit, the watch asks again.
fn curfew_lantern_night(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        let _ = call_api(world, "story.stop", json!({}));
        let day = (purge_clock(world) / 24.0).floor();
        purge_pass_until(world, (day + 1.0) * 24.0 + 21.65);
        stranger_put(world, "Corran Pike", CURFEW_CORRAN_STREET, CURFEW_STREET);
        fence_put_player(world, CURFEW_STREET, CURFEW_CORRAN_STREET + DVec3::Y * 0.6);
        curfew_hand_lantern(world, "player");
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    curfew_challenge(world, false);
    case_show(world, None)
}

/// The view day (once): the row before the trestle as at round 66's, Corran Pike, Maddy Croft
/// and Una Vell come to it; the story's view of frankpledge going.
fn curfew_view_day(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        let _ = call_api(world, "story.stop", json!({}));
        arms_despawn(world, "player's hand lantern");
        let day = (purge_clock(world) / 24.0).floor();
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "quiet", "quiet": false}),
        );
        let file = if case_before(world) {
            "dialogue/shared/talk.yarn"
        } else {
            OFFICES_YARN
        };
        crate::story::open(world, file);
        purge_pass_until(world, (day + 1.0) * 24.0 + 13.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    offices_row(world);
    // Those who present (and the one presented) between the row and the trestle.
    for (who, at) in [
        ("Corran Pike", ARMS_COURT_WATCH),
        ("Maddy Croft", ARMS_COURT_HOST),
        ("Una Vell", DVec3::new(6.3, 0.0, 0.2)),
    ] {
        stranger_put(world, who, at, ARMS_REEVE);
    }
    offices_keep(world, &["Corran Pike", "Maddy Croft", "Una Vell"]);
    case_show(world, Some("offices"))
}

/// The view from behind the reeve's shoulder, north-east of their trestle: those who present
/// facing them, the row of tithings behind them.
fn curfew_court_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(8.0, 3.0, -4.4), DVec3::new(5.9, 0.7, 0.5))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script curfew`: round 67, after the
/// bell, in the law shots' market yard by night (SHOT-ONLY: Halfbell's bar, lanterns on the
/// bar and the cross and in the watchman's hand, a cottage front for the healer's house, the
/// watch's question written as NPC AI's watch would, the clock jumped between hours). The
/// player is of the Valley, sworn into Imke Dunmore's tithing (SHOT-ONLY: as done at an
/// earlier view). At a quarter to nine Maddy Croft calls the last cups at Halfbell's bar; at
/// nine Corran Pike cries the curfew at the cross and Maddy turns their drinkers out (London,
/// 1285: no taverner to keep open after curfew); the player stays, is told again, and pays two
/// chits to sit on, the shutters closed. Out in the dark at half past ten the watch asks who
/// goes there, knows they came out of Maddy's, and lets them home, in Imke Dunmore's ten but
/// without a light ("The view will hear you were out"). At the healer's wall after eleven Una
/// Vell hears them and sees them: an eavesdropper (Rexheth, 1425; Nevell, 1517). The next
/// night with a lantern the watch lets them pass, no fault. At the view of frankpledge the
/// watch presents Maddy for keeping drinkers past the bell and the player for night-walking,
/// and Una presents the eavesdropper. `curfew_before`: the same yard and steps, the story as
/// it was.
pub fn curfew_shots(dir: String, before: bool) -> ShotScript {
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
            arms_folk(world, editor);
            offices_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 20.78;
        // Day 31, two nights before the view day (33).
        let day = 31u64;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 84.0 - day as f64,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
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
        // Received at an earlier court, Imke Dunmore answering for them, and sworn into their
        // tithing at an earlier view (SHOT-ONLY: R59's reception and R66's oath as done).
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 21.0 * 24.0 + 16.0,
                host_h: 23.0 * 24.0 + 19.0,
                received: true,
                received_h: 24.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        for q in [
            "story.stranger",
            "story.bones",
            "story.sick",
            "story.wounds",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "at", "square": at(FAIR_CROSS), "court": at(WOUNDS_COURT),
                   "hold": at(WOUNDS_HELD)}),
        ] {
            let _ = call_api(world, "story.arms", args);
        }
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "swear", "pledge": "Imke Dunmore"}),
        ] {
            let _ = call_api(world, "story.offices", args);
        }
        curfew_places(world, true);
        fence_put_player(world, ARMS_BY_IMKE, ARMS_IMKE + DVec3::Y * 0.6);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        curfew_before_moments()
    } else {
        curfew_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(10.6, 3.0, 6.6), DVec3::new(6.2, 0.75, 0.8)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..6400 {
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

/// The curfew shots' moments (round 67).
fn curfew_moments() -> Vec<LiveMoment> {
    vec![
        // A quarter to nine at Halfbell's bar.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && curfew_bar(w),
            camera: curfew_bar_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Last cups!", "Drink up."]) && case_mark(w))
                    || case_since(w) > 20.0
            },
            camera: curfew_bar_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_00_last_cups",
            when: |w| case_since(w) > 0.8,
            camera: curfew_bar_view,
            layout: story_layout,
        },
        // Nine: the bell at the cross, and the bar shut.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && curfew_ring(w),
            camera: curfew_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| (arms_barked(w, &["Curfew!"]) && case_mark(w)) || case_since(w) > 20.0,
            camera: curfew_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_01_curfew",
            when: |w| case_since(w) > 0.6,
            camera: curfew_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["That's the bell.", "Curfew. Off home"]) && case_mark(w))
                    || case_since(w) > 20.0
            },
            camera: curfew_bar_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_02_out_all_of_you",
            when: |w| case_since(w) > 0.6,
            camera: curfew_bar_view,
            layout: story_layout,
        },
        // A quarter past: told again.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && curfew_told(w),
            camera: curfew_bar_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| (arms_barked(w, &["You too,"]) && case_mark(w)) || case_since(w) > 20.0,
            camera: curfew_bar_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_03_you_too",
            when: |w| case_since(w) > 0.6,
            camera: curfew_bar_view,
            layout: story_layout,
        },
        // Two chits to sit on.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && curfew_to_maddy(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Let me sit a while longer", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_04_on_my_head",
            when: |w| stranger_said(w, "Quiet, then", 14.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // Home through the dark: the watch.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && curfew_street(w),
            camera: curfew_street_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_05_out_of_maddys",
            when: |w| case_options(w),
            camera: curfew_street_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'm of the Valley", None) || case_since(w) > 25.0,
            camera: curfew_street_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_06_the_view_will_hear",
            when: |w| {
                (stranger_said(w, "In Imke Dunmore's ten", 14.0) && case_since(w) > 1.0)
                    && case_show(w, Some("curfew"))
            },
            camera: curfew_street_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_07_the_watchs_book",
            when: |w| case_since(w) > 1.5,
            camera: curfew_street_view,
            layout: story_layout,
        },
        // Under the healer's eaves.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && curfew_eaves(w),
            camera: curfew_eaves_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Who's out there?", "Who's that at my wall?"]) && case_mark(w))
                    || case_since(w) > 40.0
            },
            camera: curfew_eaves_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_08_whos_out_there",
            when: |w| case_since(w) > 0.6,
            camera: curfew_eaves_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["The newcomer!", "I see you,"]) && case_mark(w))
                    || case_since(w) > 40.0
            },
            camera: curfew_eaves_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_09_listening_at_my_door",
            when: |w| case_since(w) > 0.6,
            camera: curfew_eaves_view,
            layout: story_layout,
        },
        // The next night, a lantern in hand.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && curfew_lantern_night(w),
            camera: curfew_street_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'm of the Valley", None) || case_since(w) > 30.0,
            camera: curfew_street_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_10_with_a_light",
            when: |w| {
                (stranger_said(w, "Imke Dunmore's, is it", 14.0) && case_since(w) > 1.0)
                    && case_show(w, Some("curfew"))
            },
            camera: curfew_street_view,
            layout: story_layout,
        },
        // The view of frankpledge.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && curfew_view_day(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["The watch presents Maddy Croft"]) && case_mark(w))
                    || case_since(w) > 80.0
            },
            camera: curfew_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_11_the_watch_presents",
            when: |w| case_since(w) > 0.8,
            camera: curfew_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["They begged one more cup", "The shutters were closed"])
                    && case_mark(w))
                    || case_since(w) > 20.0
            },
            camera: curfew_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_12_it_was_raining",
            when: |w| case_since(w) > 0.6,
            camera: curfew_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["The watch presents the newcomer"]) && case_mark(w))
                    || case_since(w) > 30.0
            },
            camera: curfew_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_13_abroad_without_a_light",
            when: |w| case_since(w) > 0.6,
            camera: curfew_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["I present the newcomer"]) && case_mark(w))
                    || case_since(w) > 30.0
            },
            camera: curfew_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_14_ears_to_my_shutters",
            when: |w| case_since(w) > 0.6,
            camera: curfew_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67_15_the_view_heard_it",
            when: |w| case_since(w) > 6.0,
            camera: offices_view_view,
            layout: story_layout,
        },
    ]
}

/// The same hours before this round: no last cups, no bell, the watch's question as it was,
/// nobody at the shutter, and a view that hears nothing of the night.
fn curfew_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && curfew_bar(w),
            camera: curfew_bar_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67b_00_no_last_cups",
            when: |w| case_since(w) > 10.0,
            camera: curfew_bar_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && curfew_ring(w),
            camera: curfew_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67b_01_no_bell",
            when: |w| case_since(w) > 10.0,
            camera: curfew_cross_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && curfew_street(w),
            camera: curfew_street_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67b_02_the_watch_as_it_was",
            when: |w| case_options(w),
            camera: curfew_street_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && curfew_eaves(w),
            camera: curfew_eaves_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67b_03_nobody_hears",
            when: |w| case_since(w) > 14.0,
            camera: curfew_eaves_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && curfew_view_day(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r67b_04_the_view_hears_nothing",
            when: |w| case_since(w) > 40.0,
            camera: offices_view_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------- Round 68: the lights on the barrow

const NECRO_YARN: &str = "dialogue/shared/necromancer.yarn";
/// The Barrows of Ruthven moved into the yard's open south-east corner (SHOT-ONLY): a grassed
/// mound, its stones, the dig at its west foot (the digger's lantern sits by it, the story's).
const NECRO_MOUND: DVec3 = DVec3::new(16.4, -0.15, 16.0);
const NECRO_MOUND_R: [f64; 3] = [3.0, 1.35, 3.6];
const NECRO_DIG: DVec3 = DVec3::new(12.6, 0.0, 15.8);
const NECRO_DIGGER: DVec3 = DVec3::new(11.8, 0.0, 14.9);
/// The player on the way out to the barrow (too far for the digger to speak), and near.
const NECRO_FAR: DVec3 = DVec3::new(4.4, 0.6, 8.6);
const NECRO_NEAR: DVec3 = DVec3::new(8.7, 0.6, 12.3);
/// The shrine and the grave the head came out of (SHOT-ONLY), on the yard's south side.
const NECRO_SHRINE: DVec3 = DVec3::new(-3.2, 0.0, 12.8);
const NECRO_GRAVE: DVec3 = DVec3::new(-1.6, 0.0, 12.9);
const NECRO_AGNET: DVec3 = DVec3::new(-0.4, 0.0, 12.0);
const NECRO_AT_GRAVE: DVec3 = DVec3::new(1.2, 0.6, 10.9);
/// The court before the reeve's trestle: the story brings the digger to its point plus
/// (1.6, 0, 0.8), before the trestle; the fire that takes the book and the bag.
const NECRO_COURT: DVec3 = DVec3::new(4.8, 0.0, -0.2);
const NECRO_BEFORE_REEVE: DVec3 = DVec3::new(6.4, 0.0, 0.6);
const NECRO_PYRE: DVec3 = DVec3::new(8.7, 0.0, -2.1);
const NECRO_COURT_AGNET: DVec3 = DVec3::new(7.95, 0.0, 0.1);
const NECRO_COURT_ME: DVec3 = DVec3::new(10.6, 0.6, 3.9);
/// The dead standing about in the grass west of the barrow (SHOT-ONLY).
const NECRO_DEAD: [DVec3; 3] = [
    DVec3::new(9.4, 0.0, 16.4),
    DVec3::new(10.6, 0.0, 18.9),
    DVec3::new(13.4, 0.0, 19.6),
];
/// The folk the yard lacks (talkers with stand-in bodies), parked off-shot.
const NECRO_FOLK: [(&str, &str, u32); 3] = [
    ("Mother Agnet", "keeper", 0x5a4a6a),
    ("Joss Arn", "shepherd", 0x6a7a4a),
    ("Bennet Crane", "digger", 0x3a3428),
];
/// The shots' day (no view, no market's court) and the night the digging began.
const NECRO_DAY: u64 = 40;

fn necro_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in NECRO_FOLK.iter().enumerate() {
        if named_entity(world, name).is_some() {
            continue;
        }
        let feet = DVec3::new(130.0 + 2.0 * i as f64, 0.0, 70.0);
        let e = editor::spawn_with(
            world,
            editor,
            (*name).into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet),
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
                StandardMaterial::hex(*hex),
            ),
            ChildOf(e),
        ));
    }
}

/// Everyone with a talk but `keep` parked far below the yard (out of every camera, their
/// markers too: the barrow's cameras look out over where `wounds_clear` parks them).
fn necro_park(world: &mut World, keep: &[&str]) {
    let names: Vec<String> = world
        .query::<(&Name, &engine_script::quest_world::Talk)>()
        .iter(world)
        .map(|(n, _)| n.as_str().to_string())
        .filter(|n| !keep.contains(&n.as_str()))
        .collect();
    for (i, n) in names.iter().enumerate() {
        if let Some(e) = named_entity(world, n)
            && let Some(mut tf) = world.get_mut::<Transform>(e)
        {
            tf.translation = DVec3::new(2.0 * i as f64, -300.0, 0.0);
        }
    }
}

/// A loose prop piece (SHOT-ONLY).
fn necro_part(
    world: &mut World,
    name: &str,
    at: DVec3,
    rot: Quat,
    scale: Vec3,
    shape: Shape,
    material: StandardMaterial,
) -> Entity {
    world
        .spawn((
            Name::new(name.to_string()),
            Transform::from_translation(at)
                .with_rotation(rot)
                .with_scale(scale),
            MeshRenderer::new(shape, material),
        ))
        .id()
}

/// The barrow (SHOT-ONLY): grass laid over the yard's corner, a long grassed mound, five
/// standing stones about it; the shrine and its graves on the yard's south side, the newest
/// one opened (before this round, closed).
fn necro_props(world: &mut World, before: bool) {
    use engine::render::MaterialPreset;
    if named_entity(world, "The Barrows of Ruthven").is_some() {
        return;
    }
    let grass = StandardMaterial::preset(MaterialPreset::Grass).with_triplanar_world();
    let soil = StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world();
    let rock = StandardMaterial::preset(MaterialPreset::Rock).with_triplanar_world();
    let one = Vec3::ONE;
    let cube = |x: f64, y: f64, z: f64| Shape::Cuboid {
        size: [x as f32, y as f32, z as f32],
    };
    necro_part(
        world,
        "The barrow's grass",
        DVec3::new(14.6, 0.012, 14.6),
        Quat::IDENTITY,
        one,
        cube(10.6, 0.02, 10.6),
        grass,
    );
    let [rx, ry, rz] = NECRO_MOUND_R;
    necro_part(
        world,
        "The Barrows of Ruthven",
        NECRO_MOUND,
        Quat::from_rotation_y(0.12),
        Vec3::new(rx as f32, ry as f32, rz as f32),
        Shape::Sphere {
            radius: 1.0,
            segments: 48,
        },
        grass,
    );
    for (i, (dx, dz, h, yaw, tilt)) in [
        (-4.6, -4.2, 1.7, 0.3, 0.05),
        (3.6, -4.8, 1.3, 1.1, -0.08),
        (4.2, 2.9, 1.9, 0.7, 0.04),
        (-2.6, 4.6, 1.2, 2.0, 0.12),
        (0.6, -5.6, 1.5, 0.2, -0.03),
    ]
    .into_iter()
    .enumerate()
    {
        necro_part(
            world,
            &format!("Barrow stone {}", i + 1),
            NECRO_MOUND + DVec3::new(dx, 0.15 + h * 0.5 - 0.1, dz),
            Quat::from_rotation_y(yaw) * Quat::from_rotation_z(tilt),
            one,
            cube(0.55, h, 0.36),
            rock,
        );
    }
    // The shrine: a stone with a cross on it, on its green; the graves before it.
    let s = NECRO_SHRINE;
    necro_part(
        world,
        "The shrine's green",
        DVec3::new(-1.9, 0.012, 12.6),
        Quat::IDENTITY,
        one,
        cube(5.4, 0.02, 4.2),
        grass,
    );
    necro_part(
        world,
        "The shrine on the green",
        s + DVec3::Y * 0.6,
        Quat::from_rotation_y(0.2),
        one,
        cube(0.7, 1.2, 0.45),
        rock,
    );
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    necro_part(
        world,
        "The shrine's cross",
        s + DVec3::Y * 1.55,
        Quat::from_rotation_y(0.2),
        one,
        cube(0.09, 0.7, 0.09),
        wood,
    );
    necro_part(
        world,
        "The shrine's cross arm",
        s + DVec3::Y * 1.66,
        Quat::from_rotation_y(0.2),
        one,
        cube(0.42, 0.08, 0.09),
        wood,
    );
    for (i, dx) in [-1.3f64, 0.0].into_iter().enumerate() {
        let g = NECRO_GRAVE + DVec3::new(dx, 0.0, 0.0);
        let opened = i == 1 && !before;
        if !opened {
            necro_part(
                world,
                &format!("Grave {}", i + 1),
                g + DVec3::Y * 0.06,
                Quat::IDENTITY,
                Vec3::new(0.45, 0.14, 1.0),
                Shape::Sphere {
                    radius: 1.0,
                    segments: 24,
                },
                grass,
            );
        }
        necro_part(
            world,
            &format!("Grave marker {}", i + 1),
            g + DVec3::new(0.0, 0.42, -1.05),
            Quat::from_rotation_x(0.06),
            one,
            cube(0.08, 0.84, 0.08),
            wood,
        );
        necro_part(
            world,
            &format!("Grave marker {} arm", i + 1),
            g + DVec3::new(0.0, 0.64, -1.04),
            Quat::from_rotation_x(0.06),
            one,
            cube(0.36, 0.07, 0.07),
            wood,
        );
    }
    if !before {
        // Simkin's grave, opened and filled again in haste: turned earth heaped, a hole dark in
        // it (laid again, it is a neat mound).
        let g = NECRO_GRAVE;
        necro_part(
            world,
            "Simkin's grave, opened",
            g + DVec3::Y * 0.05,
            Quat::IDENTITY,
            one,
            cube(0.95, 0.1, 1.9),
            soil,
        );
        necro_part(
            world,
            "Simkin's grave, the hole",
            g + DVec3::new(0.0, 0.102, -0.25),
            Quat::IDENTITY,
            one,
            cube(0.5, 0.01, 0.75),
            StandardMaterial::hex(0x050302).with_roughness(1.0),
        );
        necro_part(
            world,
            "Simkin's grave, the heap",
            g + DVec3::new(0.78, 0.12, 0.1),
            Quat::IDENTITY,
            Vec3::new(0.32, 0.22, 0.55),
            Shape::Sphere {
                radius: 1.0,
                segments: 16,
            },
            soil,
        );
    }
}

/// The dig at the barrow's foot, the digger's spade and bag, the dead standing about in the
/// grass (SHOT-ONLY: Magic's raised dead are the game's; here pale stand-ins).
fn necro_dig_props(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "The barrow dig").is_some() {
        return;
    }
    let soil = StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world();
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let one = Vec3::ONE;
    necro_part(
        world,
        "The barrow dig",
        NECRO_DIG + DVec3::new(0.5, 0.06, 0.5),
        Quat::from_rotation_y(0.4),
        Vec3::new(0.8, 0.28, 0.55),
        Shape::Sphere {
            radius: 1.0,
            segments: 24,
        },
        soil,
    );
    necro_part(
        world,
        "The barrow dig's hole",
        NECRO_DIG + DVec3::new(1.05, 0.2, 0.75),
        Quat::from_rotation_y(0.4),
        Vec3::new(0.42, 0.24, 0.36),
        Shape::Sphere {
            radius: 1.0,
            segments: 16,
        },
        StandardMaterial::hex(0x070403).with_roughness(1.0),
    );
    // The spade stuck in the heap, the bag by it.
    necro_part(
        world,
        "The digger's spade",
        NECRO_DIG + DVec3::new(0.15, 0.62, 0.25),
        Quat::from_rotation_z(0.25) * Quat::from_rotation_x(-0.1),
        one,
        Shape::Cylinder {
            radius: 0.022,
            height: 1.15,
            segments: 0,
        },
        wood,
    );
    necro_part(
        world,
        "The digger's spade blade",
        NECRO_DIG + DVec3::new(0.27, 0.08, 0.26),
        Quat::from_rotation_z(0.25),
        one,
        Shape::Cuboid {
            size: [0.04, 0.26, 0.2],
        },
        StandardMaterial::hex(0x4a4640),
    );
    necro_part(
        world,
        "The digger's bag",
        NECRO_DIGGER + DVec3::new(0.55, 0.17, 0.5),
        Quat::IDENTITY,
        Vec3::new(0.2, 0.2, 0.17),
        Shape::Sphere {
            radius: 1.0,
            segments: 16,
        },
        StandardMaterial::hex(0x5a4a32),
    );
    let bone = StandardMaterial::hex(0xcfc8b4).with_emissive([0.55, 0.66, 0.78], 0.6);
    for (i, at) in NECRO_DEAD.iter().enumerate() {
        let lean = Quat::from_rotation_y(i as f32 * 1.7 + 0.4) * Quat::from_rotation_x(0.12);
        let body = necro_part(
            world,
            &format!("Risen dead {}", i + 1),
            *at + DVec3::Y * 0.68,
            lean,
            one,
            Shape::Capsule {
                radius: 0.15,
                height: 1.05,
                segments: 0,
            },
            bone,
        );
        // Arms half raised, reaching.
        for side in [-1.0f64, 1.0] {
            world.spawn((
                Name::new(format!("Risen dead {} arm", i + 1)),
                Transform::from_xyz(side * 0.21, 0.32, -0.16).with_rotation(
                    Quat::from_rotation_x(1.0) * Quat::from_rotation_z(side as f32 * 0.12),
                ),
                MeshRenderer::new(
                    Shape::Capsule {
                        radius: 0.045,
                        height: 0.5,
                        segments: 0,
                    },
                    bone,
                ),
                ChildOf(body),
            ));
        }
        necro_part(
            world,
            &format!("Risen dead {} skull", i + 1),
            *at + DVec3::Y * 1.47,
            lean,
            one,
            Shape::Sphere {
                radius: 0.13,
                segments: 16,
            },
            bone,
        );
    }
}

/// Taken, the digger's dead lie down (SHOT-ONLY, as Magic's bones scattered in the game): each
/// risen one fallen in the grass, its skull rolled by, the glow gone out of them.
fn necro_dead_fall(world: &mut World) -> bool {
    if named_entity(world, "Fallen dead 1").is_none() {
        let bone = StandardMaterial::hex(0xbdb5a0);
        for (i, at) in NECRO_DEAD.iter().enumerate() {
            for part in ["", " skull"] {
                if let Some(e) = named_entity(world, &format!("Risen dead {}{part}", i + 1)) {
                    world.entity_mut(e).despawn();
                }
            }
            let turn = i as f32 * 2.1 + 0.3;
            necro_part(
                world,
                &format!("Fallen dead {}", i + 1),
                *at + DVec3::Y * 0.15,
                Quat::from_rotation_y(turn) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                Vec3::ONE,
                Shape::Capsule {
                    radius: 0.14,
                    height: 1.0,
                    segments: 0,
                },
                bone,
            );
            let (s, c) = (turn as f64).sin_cos();
            necro_part(
                world,
                &format!("Fallen dead {} skull", i + 1),
                *at + DVec3::new(c * 0.85, 0.12, -s * 0.85),
                Quat::from_rotation_x(0.6),
                Vec3::ONE,
                Shape::Sphere {
                    radius: 0.12,
                    segments: 16,
                },
                bone,
            );
        }
    }
    case_mark(world)
}

/// The book and the bag on the reeve's trestle, and the fire laid by it (SHOT-ONLY: the story
/// lights whatever burns there through the fire module's `fire.ignite`).
fn necro_court_props(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "The digger's book").is_some() {
        return;
    }
    let top = ARMS_TRESTLE + DVec3::Y * ARMS_TRESTLE_TOP;
    necro_part(
        world,
        "The digger's book",
        top + DVec3::new(-0.3, 0.035, 0.1),
        Quat::from_rotation_y(0.3),
        Vec3::ONE,
        Shape::Cuboid {
            size: [0.24, 0.07, 0.32],
        },
        StandardMaterial::hex(0x3a1e14),
    );
    necro_part(
        world,
        "The digger's bag on the trestle",
        top + DVec3::new(0.3, 0.15, 0.05),
        Quat::IDENTITY,
        Vec3::new(0.2, 0.17, 0.17),
        Shape::Sphere {
            radius: 1.0,
            segments: 16,
        },
        StandardMaterial::hex(0x5a4a32),
    );
    let bark = StandardMaterial::preset(MaterialPreset::Bark).with_triplanar_world();
    for i in 0..9 {
        let yaw = i as f32 * std::f32::consts::TAU / 9.0;
        let out = DVec3::new(yaw.sin() as f64, 0.0, yaw.cos() as f64) * 0.24;
        necro_part(
            world,
            &format!("The court's faggot {}", i + 1),
            NECRO_PYRE + out + DVec3::Y * 0.44,
            Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-0.5),
            Vec3::ONE,
            Shape::Cylinder {
                radius: 0.035,
                height: 1.0,
                segments: 0,
            },
            bark,
        );
    }
    world.spawn((
        Name::new("The court's fire"),
        Transform::from_translation(NECRO_PYRE + DVec3::Y * 0.05),
        engine::world::Combustible {
            fuel_kg: 6.0,
            moisture: 0.05,
            ignition_c: 250.0,
            ..Default::default()
        },
        engine_fire::FlameShape {
            radius: 0.38,
            height: 1.3,
            offset: [0.0; 3],
        },
        engine_fire::FlameLines(engine_fire::props::campfire_flame_lines(0x10D68)),
        // Laid, not lit: the court lights it for the burning (fire.ignite).
        engine_fire::ContainedFire { perpetual: false },
    ));
}

/// The digger's hand lantern held out on the left, toward the yard (SHOT-ONLY).
fn necro_hand_lantern(world: &mut World) {
    let name = "Bennet Crane's hand lantern";
    if named_entity(world, name).is_some() {
        return;
    }
    let Some(h) = named_entity(world, "Bennet Crane") else {
        return;
    };
    let hand = DVec3::new(-0.42, 0.8, -0.12);
    world.spawn((
        Name::new(name),
        Transform::from_translation(hand),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.13, 0.19, 0.13],
            },
            StandardMaterial::hex(CURFEW_LAMP).with_emissive([1.0, 0.66, 0.3], 50.0),
        ),
        ChildOf(h),
    ));
    world.spawn((
        Name::new(format!("{name} light")),
        Transform::from_translation(hand + DVec3::new(-0.1, 0.0, 0.0)),
        engine::render::PointLight {
            color: [1.0, 0.64, 0.32],
            intensity_lm: 220.0,
            range: 8.0,
            radius: 0.05,
        },
        ChildOf(h),
    ));
}

fn necro_state(world: &mut World) -> Value {
    call_api(world, "story.necromancer", json!({})).unwrap_or_default()
}

/// The story's barrow going (or not, by itself), its places the yard's (SHOT-ONLY).
fn necro_places(world: &mut World, quiet: bool) {
    let at = |v: DVec3| json!([v.x, v.y, v.z]);
    let _ = call_api(
        world,
        "story.necromancer",
        json!({"act": "at", "at": at(NECRO_DIG), "court": at(NECRO_COURT),
               "hold": at(WOUNDS_HELD), "shrine": at(NECRO_SHRINE), "fire": at(NECRO_PYRE)}),
    );
    let _ = call_api(
        world,
        "story.necromancer",
        json!({"act": "quiet", "quiet": quiet}),
    );
}

/// The shots' talk with `who`, the player put at `me` before them; the Story tab on
/// necromancer.yarn (before this round, the shared talk).
fn necro_talk(world: &mut World, who: &str, me: DVec3) -> bool {
    let Some(at) = bones_at(world, who) else {
        return false;
    };
    let _ = call_api(world, "story.stop", json!({}));
    fence_put_player(world, me, at);
    let file = if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        NECRO_YARN
    };
    fence_talk(world, who, file);
    world.resource_mut::<OfficesShot>().with = who.into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Half past nine in the morning (once): Mother Agnet at the graves by the shrine, the player
/// coming over; the barrow's story going from now (two nights dug).
fn necro_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let keep = [
            "Mother Agnet",
            "Corran Pike",
            "Aldous Penn",
            "Bennet Crane",
            "Joss Arn",
        ];
        necro_park(world, &keep);
        stranger_put(world, "Mother Agnet", NECRO_AGNET, NECRO_GRAVE);
        stranger_put(world, "Corran Pike", CURFEW_CORRAN_CROSS, FAIR_CROSS);
        stranger_put(world, "Aldous Penn", ARMS_REEVE, ARMS_TRESTLE);
        offices_keep(world, &keep);
        fence_put_player(world, NECRO_AT_GRAVE, NECRO_AGNET + DVec3::Y * 0.6);
        let before = case_before(world);
        necro_props(world, before);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    static GO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !GO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        necro_places(world, false);
        let file = if case_before(world) {
            "dialogue/shared/talk.yarn"
        } else {
            NECRO_YARN
        };
        crate::story::open(world, file);
    }
    case_show(world, None)
}

/// The graves, the keeper by the opened one, over the player's shoulder.
fn necro_grave_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let g = NECRO_GRAVE + DVec3::new(0.3, 0.0, 0.0);
    let dir = DVec3::new(g.x - p.x, 0.0, g.z - p.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let side = DVec3::new(-dir.z, 0.0, dir.x);
    (
        DVec3::new(p.x, 0.0, p.z) - dir * 2.6 + side * 1.6 + DVec3::Y * 2.0,
        g + DVec3::Y * 0.55,
    )
}

/// Corran Pike by the cross.
fn necro_to_corran(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    necro_talk(
        world,
        "Corran Pike",
        CURFEW_CORRAN_CROSS + DVec3::new(1.5, 0.6, 1.0),
    )
}

/// The reeve behind their trestle.
fn necro_to_reeve(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    necro_talk(world, "Aldous Penn", DVec3::new(6.5, 0.6, 0.35))
}

/// The night out to the barrow (once each): twenty past eleven, the yard dark; the digger at
/// the barrow's foot with a lantern, the dead standing about in the grass (before this round:
/// nobody, nothing). The first night the player is on the way out (too far to be spoken to)
/// and the barrow's panel shows; the second they are near at once.
fn necro_night(world: &mut World, n: u8) -> bool {
    static ONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static TWO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let once = if n == 1 { &ONE } else { &TWO };
    if !once.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        if n == 1 {
            purge_pass_to(world, 23.33);
        } else {
            // The shots' clock stands still: on to the next night outright (from the night of
            // the clock's hour, before noon counting as the night before).
            let night = ((purge_clock(world) - 12.0) / 24.0).floor();
            purge_pass_until(world, (night + 1.0) * 24.0 + 23.33);
        }
        word_sky(world, 20.9);
        let before = case_before(world);
        if !before {
            stranger_put(world, "Bennet Crane", NECRO_DIGGER, NECRO_DIG + DVec3::X);
            necro_hand_lantern(world);
            necro_dig_props(world);
        }
        let (me, toward) = if n == 1 {
            (NECRO_FAR, NECRO_DIG + DVec3::Y * 0.6)
        } else {
            (NECRO_NEAR, NECRO_DIGGER + DVec3::Y * 0.6)
        };
        fence_put_player(world, me, toward);
        world.resource_mut::<OfficesShot>().with = "Bennet Crane".into();
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    crate::story::open(
        world,
        if case_before(world) {
            "dialogue/shared/talk.yarn"
        } else {
            NECRO_YARN
        },
    );
    case_show(world, if n == 1 { Some("necromancer") } else { None })
}

/// Over the player's shoulder out to the barrow: the lantern on the grass, the stones.
fn necro_barrow_wide(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let to = DVec3::new(13.6, 0.7, 16.0);
    let dir = DVec3::new(to.x - p.x, 0.0, to.z - p.z).normalize();
    let side = DVec3::new(-dir.z, 0.0, dir.x);
    (p - dir * 4.6 - side * 2.0 + DVec3::Y * 2.3, to)
}

/// Closer (once): the player walks up within the digger's speaking (the story starts the
/// talk itself).
fn necro_closer(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        fence_put_player(world, NECRO_NEAR, NECRO_DIGGER + DVec3::Y * 0.6);
        world.resource_mut::<CaseShot>().panel = None;
    }
    case_mark(world)
}

/// The player and the digger, the barrow behind.
fn necro_meet_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let q = bones_at(world, "Bennet Crane").unwrap_or(NECRO_DIGGER);
    let dir = DVec3::new(q.x - p.x, 0.0, q.z - p.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let side = DVec3::new(-dir.z, 0.0, dir.x);
    (
        DVec3::new(p.x, 0.0, p.z) - dir * 3.3 - side * 2.1 + DVec3::Y * 2.2,
        DVec3::new(q.x, 0.0, q.z) + dir * 1.4 + DVec3::Y * 0.75,
    )
}

/// Noon the next day (once): the court before the reeve's trestle; the digger stood before
/// it, the marshal by, the keeper and the player watching, the book and the bag on the trestle
/// and the fire laid. Before this round, the same noon with nobody to try.
fn necro_court_day(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        let before = case_before(world);
        if !before {
            stranger_put(world, "Bennet Crane", NECRO_BEFORE_REEVE, ARMS_REEVE);
            necro_court_props(world);
        }
        stranger_put(world, "Aldous Penn", ARMS_REEVE, NECRO_BEFORE_REEVE);
        stranger_put(world, "Corran Pike", ARMS_COURT_WATCH, NECRO_BEFORE_REEVE);
        stranger_put(world, "Mother Agnet", NECRO_COURT_AGNET, ARMS_TRESTLE);
        fence_put_player(world, NECRO_COURT_ME, ARMS_TRESTLE + DVec3::Y * 0.6);
        let day = necro_state(world)["court"]["day"].as_f64();
        match day {
            Some(d) => purge_pass_until(world, d * 24.0 + 12.02),
            None => purge_pass_to(world, 12.02),
        }
        word_sky(world, 12.0);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, None)
}

fn necro_court_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(11.0, 2.5, 3.6), DVec3::new(6.6, 0.9, -0.5))
}

fn necro_fire_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(11.2, 1.9, 1.2), DVec3::new(7.9, 0.8, -1.3))
}

/// "Into the fire with it": the book and the bag gone from the trestle into the flames.
fn necro_burn(world: &mut World) -> bool {
    for name in ["The digger's book", "The digger's bag on the trestle"] {
        if let Some(e) = named_entity(world, name) {
            world.entity_mut(e).despawn();
        }
    }
    case_mark(world)
}

/// The afternoon (once): the keeper at Simkin's grave with the head, the player with them.
fn necro_lay_day(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        purge_pass_to(world, 14.5);
        word_sky(world, 14.5);
        stranger_put(world, "Mother Agnet", NECRO_AGNET, NECRO_GRAVE);
        stranger_put(
            world,
            "Bennet Crane",
            DVec3::new(140.0, 0.0, 70.0),
            DVec3::ZERO,
        );
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    necro_talk(world, "Mother Agnet", NECRO_AT_GRAVE)
}

/// Laid again: the hole filled, the grave a neat mound.
fn necro_fill(world: &mut World) -> bool {
    use engine::render::MaterialPreset;
    for name in [
        "Simkin's grave, the hole",
        "Simkin's grave, the heap",
        "Simkin's grave, opened",
    ] {
        if let Some(e) = named_entity(world, name) {
            world.entity_mut(e).despawn();
        }
    }
    if named_entity(world, "Simkin's grave, laid").is_none() {
        necro_part(
            world,
            "Simkin's grave, laid",
            NECRO_GRAVE + DVec3::Y * 0.07,
            Quat::IDENTITY,
            Vec3::new(0.47, 0.16, 1.0),
            Shape::Sphere {
                radius: 1.0,
                segments: 24,
            },
            StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world(),
        );
    }
    true
}

/// `editor --headless --size 2560x1440 --shots <dir> --script necromancer`
/// (`necromancer_before`): round 68, the lights on the barrow, in the law market's yard with
/// the Barrows of Ruthven, a shrine and its graves set up in it (SHOT-ONLY). Mother Agnet cries
/// out at Simkin's opened grave and tells of the skull gone; Corran Pike saw a lantern on the
/// barrow; with two signs the reeve gives a warrant and a bounty. By night the digger (Bennet
/// Crane, a stand-in for Magic's necromancer) is at the barrow's foot with a lantern, the dead
/// standing about in the grass (SHOT-ONLY), and speaks first: half the hoard for silence. The
/// next night, in the reeve's name: taken. At noon the court before the reeve's trestle: no
/// harm done, so the digger swears and goes free, the book and the bag burn in the fire the
/// story lights, and the keeper lays the head in its grave again. Before this round the same
/// places and hours have none of it.
pub fn necro_shots(dir: String, before: bool) -> ShotScript {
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
            arms_folk(world, editor);
            offices_folk(world, editor);
            necro_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 9.3;
        let day = NECRO_DAY;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 84.0 - day as f64,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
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
        // Received at an earlier court, Imke Dunmore answering for them, and sworn into their
        // tithing (SHOT-ONLY: R59's reception and R66's oath as done).
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 30.0 * 24.0 + 16.0,
                host_h: 32.0 * 24.0 + 19.0,
                received: true,
                received_h: 33.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        for q in [
            "story.stranger",
            "story.bones",
            "story.sick",
            "story.wounds",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "at", "square": at(FAIR_CROSS), "court": at(WOUNDS_COURT),
                   "hold": at(WOUNDS_HELD)}),
        ] {
            let _ = call_api(world, "story.arms", args);
        }
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "swear", "pledge": "Imke Dunmore"}),
        ] {
            let _ = call_api(world, "story.offices", args);
        }
        curfew_places(world, true);
        // Digging since two nights ago; the story kept still till the morning's first look.
        let _ = call_api(
            world,
            "story.necromancer",
            json!({"act": "begin", "day": day as i64 - 2}),
        );
        necro_places(world, true);
        fence_put_player(world, NECRO_AT_GRAVE, NECRO_AGNET + DVec3::Y * 0.6);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        necro_before_moments()
    } else {
        necro_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(4.6, 2.6, 15.4), DVec3::new(-1.6, 0.6, 12.6)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..6400 {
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

/// The barrow shots' moments (round 68).
fn necro_moments() -> Vec<LiveMoment> {
    vec![
        // Morning at the graves: the keeper's cry.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && necro_morning(w),
            camera: necro_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Who's been at Simkin's grave?"]) && case_mark(w))
                    || case_since(w) > 25.0
            },
            camera: necro_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_00_who_opened_it",
            when: |w| case_since(w) > 0.8,
            camera: necro_grave_view,
            layout: story_layout,
        },
        // Her tale.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && necro_talk(w, "Mother Agnet", NECRO_AT_GRAVE),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "You look troubled, Mother.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_01_the_skull_is_gone",
            when: |w| stranger_said(w, "But I know my graves", 16.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // The watch saw the lights.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && necro_to_corran(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Seen anything odd of a night?", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_02_a_lantern_on_the_mound",
            when: |w| stranger_said(w, "Grave robbers, I thought", 16.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // The reeve's warrant.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && necro_to_reeve(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w)
                    && case_choose(w, "Something is wrong out on the barrows.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_03_the_reeves_warrant",
            when: |w| stranger_said(w, "Here's my warrant", 18.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // Night: the lights on the barrow.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && necro_night(w, 1),
            camera: necro_barrow_wide,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_04_the_lights_on_the_barrow",
            when: |w| case_since(w) > 3.0,
            camera: necro_barrow_wide,
            layout: story_layout,
        },
        // Nearer: the digger speaks first.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 0.5 && necro_closer(w),
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_05_stand_where_the_lights_on_you",
            when: |w| case_options(w),
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "What are you digging for?", None) || case_since(w) > 25.0,
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_06_half_of_it_for_silence",
            when: |w| case_heard(w, "Half of it's yours"),
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "I'll think on it.", None) || case_since(w) > 25.0,
            camera: necro_meet_view,
            layout: story_layout,
        },
        // The next night, in the reeve's name.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && necro_night(w, 2),
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_options(w),
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "In the reeve's name", Some(true)) || case_since(w) > 25.0,
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| stranger_said(w, "The reeve's name. Hm.", 16.0) && necro_dead_fall(w),
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_07_in_the_reeves_name",
            when: |w| case_since(w) > 1.2,
            camera: necro_meet_view,
            layout: story_layout,
        },
        // Noon: the court before the reeve's trestle.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && necro_court_day(w),
            camera: necro_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Bring the digger forward."]) && case_mark(w))
                    || case_since(w) > 40.0
            },
            camera: necro_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_08_bring_the_digger_forward",
            when: |w| case_since(w) > 0.8,
            camera: necro_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["I meant to find gold"]) && case_mark(w)) || case_since(w) > 25.0
            },
            camera: necro_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_09_i_swear_on_the_book",
            when: |w| case_since(w) > 0.6,
            camera: necro_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Into the fire with it"]) && necro_burn(w))
                    || case_since(w) > 30.0
            },
            camera: necro_fire_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_10_into_the_fire",
            when: |w| case_since(w) > 1.2,
            camera: necro_fire_view,
            layout: story_layout,
        },
        // The afternoon: the head laid again.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 4.0 && necro_lay_day(w),
            camera: necro_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "About the head from the bag.", None))
                    || case_since(w) > 25.0
            },
            camera: necro_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_11_back_it_goes",
            when: |w| {
                stranger_said(w, "Back it goes", 16.0) && case_since(w) > 1.0 && necro_fill(w)
            },
            camera: necro_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (stranger_said(w, "There. The flats", 16.0) && case_since(w) > 1.5)
                    && case_show(w, Some("necromancer"))
            },
            camera: necro_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68_12_the_barrow_quiet",
            when: |w| case_since(w) > 1.5,
            camera: necro_grave_view,
            layout: story_layout,
        },
    ]
}

/// The same places and hours before this round: the graves untouched and nobody crying out,
/// the watch with nothing to tell, the barrow dark at night, and nobody at the cross at noon.
fn necro_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && necro_morning(w),
            camera: necro_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68b_00_the_graves_untouched",
            when: |w| case_since(w) > 12.0,
            camera: necro_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && necro_to_corran(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68b_01_the_watch_saw_nothing",
            when: |w| standing_greeted(w) && case_since(w) > 3.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && necro_night(w, 1),
            camera: necro_barrow_wide,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68b_02_the_barrow_dark",
            when: |w| case_since(w) > 8.0,
            camera: necro_barrow_wide,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 0.5 && necro_closer(w),
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68b_03_nobody_digging",
            when: |w| case_since(w) > 10.0,
            camera: necro_meet_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && necro_court_day(w),
            camera: necro_court_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r68b_04_no_court",
            when: |w| case_since(w) > 20.0,
            camera: necro_court_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------------- round 69: the dead walk

const REV_YARN: &str = "dialogue/shared/revenant.yarn";
/// Hob Brisk's grave, new-dug east of Simkin's by the shrine (SHOT-ONLY); the keeper and the
/// player by it by day, and the player watching it by night.
const REV_GRAVE: DVec3 = DVec3::new(-0.3, 0.0, 12.9);
const REV_AGNET: DVec3 = DVec3::new(0.85, 0.0, 12.3);
const REV_AT_GRAVE: DVec3 = DVec3::new(2.0, 0.6, 10.9);
const REV_WATCH_AGNET: DVec3 = DVec3::new(-1.45, 0.0, 12.2);
/// The player down the yard before coming to the watch, beyond the meeting reach.
const REV_WATCH_BACK: DVec3 = DVec3::new(7.6, 0.6, 8.0);
const REV_WATCH_ME: DVec3 = DVec3::new(2.55, 0.6, 12.5);
/// The keeper's lantern set down at the grave's head, lighting the dead from the front.
const REV_WATCH_LAMP: DVec3 = DVec3::new(0.45, 0.0, 12.0);
/// The bakery (the yard's limewashed cottage, its door on the east face): Hob at the door by
/// night, Ama Brisk before it by day, the player coming up the lane.
const REV_DOOR: DVec3 = DVec3::new(2.6, 0.0, 5.55);
const REV_AMA: DVec3 = DVec3::new(2.85, 0.0, 5.05);
const REV_LANE_ME: DVec3 = DVec3::new(7.2, 0.6, 8.6);
const REV_AT_DOOR: DVec3 = DVec3::new(4.4, 0.6, 4.5);
/// Noon at the opened grave: the keeper across it (between it and Simkin's), Ama at its foot,
/// the player on the east side.
const REV_NOON_AGNET: DVec3 = DVec3::new(-1.0, 0.0, 13.3);
const REV_NOON_AMA: DVec3 = DVec3::new(-0.2, 0.0, 14.7);
const REV_NOON_ME: DVec3 = DVec3::new(2.7, 0.6, 13.6);
/// The folk the yard lacks (talkers with stand-in bodies), parked off-shot; Hob Brisk walks.
const REV_FOLK: [(&str, &str, u32); 2] = [
    ("Mother Agnet", "keeper", 0x5a4a6a),
    ("Ama Brisk", "baker", 0x8a6a4a),
];
/// The shots' day: the morning after the first night walked (the shots begin the night
/// before, the day of the burial).
const REV_DAY: u64 = 40;
const REV_SHROUD: u32 = 0xc9c3b0;

fn rev_folk(world: &mut World, editor: &mut Editor, before: bool) {
    for (i, (name, tag, hex)) in REV_FOLK.iter().enumerate() {
        if named_entity(world, name).is_some() {
            continue;
        }
        let feet = DVec3::new(136.0 + 2.0 * i as f64, 0.0, 70.0);
        let e = editor::spawn_with(
            world,
            editor,
            (*name).into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet),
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
                StandardMaterial::hex(*hex),
            ),
            ChildOf(e),
        ));
    }
    if before || named_entity(world, "Hob Brisk").is_some() {
        return;
    }
    // The dead in grave-clothes (the game's walker is NPC AI's fighter, lame and slumped, in
    // its shroud): pale, the arms out before it, the head wrapped.
    let e = editor::spawn_with(
        world,
        editor,
        "Hob Brisk".into(),
        vec![("Talk", json!({"tags": ["dead"]}))],
        Transform::from_translation(DVec3::new(140.0, 0.0, 70.0)),
    );
    let shroud = StandardMaterial::hex(REV_SHROUD).with_emissive([0.55, 0.66, 0.8], 9.0);
    world.spawn((
        Name::new("Hob Brisk (grave-clothes)"),
        Transform::from_xyz(0.0, 0.74, 0.0).with_rotation(Quat::from_rotation_x(0.1)),
        MeshRenderer::new(
            Shape::Capsule {
                radius: 0.23,
                height: 1.22,
                segments: 0,
            },
            shroud,
        ),
        ChildOf(e),
    ));
    world.spawn((
        Name::new("Hob Brisk (head wrapped)"),
        Transform::from_xyz(0.0, 1.5, -0.08),
        MeshRenderer::new(
            Shape::Sphere {
                radius: 0.14,
                segments: 16,
            },
            shroud,
        ),
        ChildOf(e),
    ));
    for side in [-1.0f64, 1.0] {
        world.spawn((
            Name::new("Hob Brisk (arm)"),
            Transform::from_xyz(side * 0.24, 1.08, -0.2).with_rotation(
                Quat::from_rotation_x(1.25) * Quat::from_rotation_z(side as f32 * 0.1),
            ),
            MeshRenderer::new(
                Shape::Capsule {
                    radius: 0.055,
                    height: 0.55,
                    segments: 0,
                },
                shroud,
            ),
            ChildOf(e),
        ));
    }
}

/// The bakery's sign of life (SHOT-ONLY): loaves on a bench by the door, and the ladder still
/// against the wall Hob fell from.
fn rev_bakery_props(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "The bakery bench").is_some() {
        return;
    }
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let one = Vec3::ONE;
    let [hx, _, hz] = CURFEW_HOUSE_HALF;
    let c = CURFEW_HOUSE;
    necro_part(
        world,
        "The bakery bench",
        c + DVec3::new(hx + 0.35, 0.21, -1.0),
        Quat::IDENTITY,
        one,
        Shape::Cuboid {
            size: [0.42, 0.42, 0.9],
        },
        wood,
    );
    let crust = StandardMaterial::hex(0x9a6a34).with_roughness(0.8);
    for (i, dz) in [-1.28f64, -1.0, -0.72].into_iter().enumerate() {
        necro_part(
            world,
            &format!("A loaf {}", i + 1),
            c + DVec3::new(hx + 0.35, 0.48, dz),
            Quat::from_rotation_y(i as f32 * 0.5),
            Vec3::new(0.12, 0.07, 0.1),
            Shape::Sphere {
                radius: 1.0,
                segments: 16,
            },
            crust,
        );
    }
    // The ladder leaning on the south gable.
    let foot = c + DVec3::new(0.35, 0.0, hz + 0.75);
    let lean = Quat::from_rotation_x(-0.3);
    for side in [-0.22f64, 0.22] {
        necro_part(
            world,
            "The bakery ladder rail",
            foot + DVec3::new(side, 1.25, -0.37),
            lean,
            one,
            Shape::Cuboid {
                size: [0.06, 2.6, 0.06],
            },
            wood,
        );
    }
    for k in 0..7 {
        let y = 0.25 + k as f64 * 0.34;
        necro_part(
            world,
            "The bakery ladder rung",
            foot + DVec3::new(0.0, y, -y * 0.3),
            lean,
            one,
            Shape::Cuboid {
                size: [0.46, 0.04, 0.04],
            },
            wood,
        );
    }
}

/// Hob Brisk's grave, new-dug: turned earth heaped, a fresh-cut cross (SHOT-ONLY; before this
/// round, nobody new lies there).
fn rev_grave_props(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Hob Brisk's grave").is_some() {
        return;
    }
    let soil = StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world();
    let new_wood = StandardMaterial::hex(0xb89a6a).with_roughness(0.85);
    let g = REV_GRAVE;
    necro_part(
        world,
        "Hob Brisk's grave",
        g + DVec3::Y * 0.05,
        Quat::IDENTITY,
        Vec3::new(0.52, 0.2, 1.05),
        Shape::Sphere {
            radius: 1.0,
            segments: 24,
        },
        soil,
    );
    necro_part(
        world,
        "Hob Brisk's cross",
        g + DVec3::new(0.0, 0.45, -1.1),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cuboid {
            size: [0.08, 0.9, 0.08],
        },
        new_wood,
    );
    necro_part(
        world,
        "Hob Brisk's cross arm",
        g + DVec3::new(0.0, 0.68, -1.09),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cuboid {
            size: [0.38, 0.07, 0.07],
        },
        new_wood,
    );
}

/// Noon: the grave opened, the earth banked round it and heaped beside, the corpse in its
/// shroud at the bottom (SHOT-ONLY).
fn rev_open_grave(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Hob Brisk's grave, opened").is_some() {
        return;
    }
    if let Some(e) = named_entity(world, "Hob Brisk's grave") {
        world.entity_mut(e).despawn();
    }
    let soil = StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world();
    let g = REV_GRAVE;
    let one = Vec3::ONE;
    let cube = |x: f64, y: f64, z: f64| Shape::Cuboid {
        size: [x as f32, y as f32, z as f32],
    };
    necro_part(
        world,
        "Hob Brisk's grave, opened",
        g + DVec3::Y * 0.006,
        Quat::IDENTITY,
        one,
        cube(0.66, 0.012, 1.85),
        StandardMaterial::hex(0x070504).with_roughness(1.0),
    );
    for (name, at, size) in [
        ("west bank", DVec3::new(-0.46, 0.15, 0.0), (0.26, 0.3, 2.2)),
        ("east bank", DVec3::new(0.46, 0.15, 0.0), (0.26, 0.3, 2.2)),
        ("head bank", DVec3::new(0.0, 0.15, -1.05), (0.66, 0.3, 0.26)),
        ("foot bank", DVec3::new(0.0, 0.15, 1.05), (0.66, 0.3, 0.26)),
    ] {
        necro_part(
            world,
            &format!("Hob Brisk's grave, {name}"),
            g + at,
            Quat::IDENTITY,
            one,
            cube(size.0, size.1, size.2),
            soil,
        );
    }
    necro_part(
        world,
        "Hob Brisk's grave, the heap",
        g + DVec3::new(1.05, 0.2, 0.15),
        Quat::from_rotation_y(0.2),
        Vec3::new(0.42, 0.34, 0.85),
        Shape::Sphere {
            radius: 1.0,
            segments: 16,
        },
        soil,
    );
    // The spade stuck in the heap.
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    necro_part(
        world,
        "The keeper's spade",
        g + DVec3::new(1.2, 0.85, 0.55),
        Quat::from_rotation_z(0.18),
        one,
        Shape::Capsule {
            radius: 0.025,
            height: 0.95,
            segments: 0,
        },
        wood,
    );
    necro_part(
        world,
        "The keeper's spade blade",
        g + DVec3::new(1.12, 0.36, 0.55),
        Quat::from_rotation_z(0.18),
        one,
        cube(0.02, 0.26, 0.19),
        StandardMaterial::hex(0x4a4640).with_metallic(0.8),
    );
    // The corpse in its shroud, head to the cross.
    let shroud = StandardMaterial::hex(REV_SHROUD).with_roughness(0.9);
    necro_part(
        world,
        "Hob Brisk's corpse",
        g + DVec3::new(0.0, 0.17, 0.1),
        Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
        one,
        Shape::Capsule {
            radius: 0.17,
            height: 1.25,
            segments: 0,
        },
        shroud,
    );
    necro_part(
        world,
        "Hob Brisk's corpse, the head",
        g + DVec3::new(0.0, 0.17, -0.66),
        Quat::IDENTITY,
        one,
        Shape::Sphere {
            radius: 0.13,
            segments: 16,
        },
        shroud,
    );
}

/// "Here is your absolution, on your breast": the keeper's charter on the shroud, sealed.
fn rev_absolution(world: &mut World) -> bool {
    if named_entity(world, "The absolution").is_none() {
        let g = REV_GRAVE;
        necro_part(
            world,
            "The absolution",
            g + DVec3::new(0.0, 0.35, -0.22),
            Quat::from_rotation_y(0.08),
            Vec3::ONE,
            Shape::Cuboid {
                size: [0.24, 0.01, 0.3],
            },
            StandardMaterial::hex(0xeadfb8).with_roughness(0.7),
        );
        necro_part(
            world,
            "The absolution's seal",
            g + DVec3::new(0.02, 0.36, -0.05),
            Quat::IDENTITY,
            Vec3::new(1.0, 0.35, 1.0),
            Shape::Sphere {
                radius: 0.035,
                segments: 12,
            },
            StandardMaterial::hex(0x8a1a16).with_roughness(0.4),
        );
    }
    case_mark(world)
}

fn rev_state(world: &mut World) -> Value {
    call_api(world, "story.revenant", json!({})).unwrap_or_default()
}

/// The story's dead going (or not, by itself), its places the yard's (SHOT-ONLY).
fn rev_places(world: &mut World, quiet: bool) {
    let at = |v: DVec3| json!([v.x, v.y, v.z]);
    let _ = call_api(
        world,
        "story.revenant",
        json!({"act": "at", "grave": at(REV_GRAVE), "home": at(REV_DOOR),
               "pyre": at(NECRO_PYRE)}),
    );
    let _ = call_api(
        world,
        "story.revenant",
        json!({"act": "quiet", "quiet": quiet}),
    );
}

fn rev_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        REV_YARN
    }
}

/// The shots' talk with `who`, the player put at `me` before them.
fn rev_talk(world: &mut World, who: &str, me: DVec3) -> bool {
    let Some(at) = bones_at(world, who) else {
        return false;
    };
    let _ = call_api(world, "story.stop", json!({}));
    fence_put_player(world, me, at);
    let file = rev_file(world);
    fence_talk(world, who, file);
    world.resource_mut::<OfficesShot>().with = who.into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Hob Brisk's stand-in, risen at `at` (sunk `sink` m into the earth), facing `toward`.
fn rev_dead_at(world: &mut World, at: DVec3, toward: DVec3, sink: f64) {
    stranger_put(world, "Hob Brisk", at, toward);
    if let Some(e) = named_entity(world, "Hob Brisk")
        && let Some(mut tf) = world.get_mut::<Transform>(e)
    {
        tf.translation.y = -sink;
    }
}

/// The first night (once): twenty past eleven, the lane dark, the bakery's shutter lit; the
/// dead come up the lane to the door, the player down the lane. The story's dead walk from
/// now (SHOT-ONLY: the walk forced before its hour, half past midnight, whose sky the editor
/// renders all but black). Before this round, the same lane and hour with nobody in it.
fn rev_first_night(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let keep = ["Mother Agnet", "Ama Brisk", "Aldous Penn", "Hob Brisk"];
        necro_park(world, &keep);
        // Ama abed inside; the keeper home; the reeve at the trestle.
        stranger_put(world, "Ama Brisk", CURFEW_HOUSE, REV_DOOR);
        stranger_put(
            world,
            "Mother Agnet",
            DVec3::new(150.0, 0.0, 80.0),
            DVec3::ZERO,
        );
        stranger_put(world, "Aldous Penn", ARMS_REEVE, ARMS_TRESTLE);
        offices_keep(world, &keep);
        rev_dead_at(world, REV_DOOR, CURFEW_HOUSE, 0.0);
        fence_put_player(world, REV_LANE_ME, REV_DOOR + DVec3::Y * 0.6);
        world.resource_mut::<OfficesShot>().with = "Hob Brisk".into();
        rev_places(world, false);
        rev_walking(world, Some(true));
        let file = rev_file(world);
        crate::story::open(world, file);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, None)
}

/// The shots' night: the dead walking whatever the hour (`None`: by the hour again).
fn rev_walking(world: &mut World, on: Option<bool>) {
    let _ = call_api(
        world,
        "story.revenant",
        json!({"act": "walking", "walking": on}),
    );
}

/// Down the lane at the bakery door, the dead at it, the shutter's light on them.
fn rev_door_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(7.9, 1.75, 9.4), DVec3::new(2.5, 0.95, 5.45))
}

/// Twenty past nine (once): the dead gone; Ama Brisk out before the door, the player coming
/// up the lane (the morning's cry is the story's).
fn rev_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        rev_dead_at(world, DVec3::new(142.0, 0.0, 70.0), DVec3::ZERO, 300.0);
        rev_walking(world, None);
        purge_pass_until(world, REV_DAY as f64 * 24.0 + 9.33);
        word_sky(world, 9.33);
        stranger_put(world, "Ama Brisk", REV_AMA, REV_AT_DOOR);
        stranger_put(world, "Mother Agnet", REV_AGNET, REV_GRAVE);
        fence_put_player(world, REV_AT_DOOR, REV_AMA + DVec3::Y * 0.6);
        world.resource_mut::<OfficesShot>().with = "Ama Brisk".into();
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, None)
}

/// Up the lane at the bakery front: Ama before the door, the loaves on the bench, the ladder
/// at the gable, the player before Ama.
fn rev_bakery_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(7.3, 1.95, 8.6), DVec3::new(2.9, 0.95, 4.9))
}

/// The keeper at the new grave, the player by them.
fn rev_to_agnet(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    rev_talk(world, "Mother Agnet", REV_AT_GRAVE)
}

/// Over the player's shoulder to the keeper by the new grave, the shrine behind.
fn rev_grave_view(world: &mut World) -> (DVec3, DVec3) {
    let p = fence_player_at(world);
    let g = DVec3::new(0.3, 0.0, 12.6);
    let dir = DVec3::new(g.x - p.x, 0.0, g.z - p.z)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let side = DVec3::new(-dir.z, 0.0, dir.x);
    (
        DVec3::new(p.x, 0.0, p.z) - dir * 2.5 + side * 1.5 + DVec3::Y * 2.0,
        g + DVec3::Y * 0.65,
    )
}

/// The watch (once): the next night at twenty past eleven (the walk forced, as the first
/// night's), the keeper by the grave with a lantern, the player across it; the dead coming up
/// out of the turned earth (the story conjures it from here). Before this round: the graves
/// quiet.
fn rev_watch_night(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        stranger_put(world, "Mother Agnet", REV_WATCH_AGNET, REV_GRAVE);
        stranger_put(world, "Ama Brisk", CURFEW_HOUSE, REV_DOOR);
        curfew_hand_lantern(world, "Mother Agnet");
        rev_watch_lamp(world);
        // Kept back from the grave while the eye takes to the dark (the dead are met only
        // with the player at the grave).
        fence_put_player(world, REV_WATCH_BACK, REV_GRAVE + DVec3::Y * 0.6);
        if !case_before(world) {
            rev_dead_at(
                world,
                REV_GRAVE + DVec3::new(0.0, 0.0, 0.15),
                DVec3::new(2.3, 0.0, 10.6),
                0.5,
            );
        }
        world.resource_mut::<OfficesShot>().with = "Hob Brisk".into();
        rev_walking(world, Some(true));
        purge_pass_until(world, REV_DAY as f64 * 24.0 + 23.33);
        word_sky(world, 20.9);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    // The view's exposure settles to the night first (some 40 frames after the bright
    // morning).
    static DARK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(40);
    let left = DARK.load(std::sync::atomic::Ordering::SeqCst);
    if left > 0 {
        DARK.store(left - 1, std::sync::atomic::Ordering::SeqCst);
        return false;
    }
    // The story sends the keeper to the grave as the dead rise (the errand the game walks);
    // kept where the shot put them. Then the player comes to the grave.
    static KEPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !KEPT.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_keep(world, &["Mother Agnet"]);
        stranger_put(world, "Mother Agnet", REV_WATCH_AGNET, REV_GRAVE);
        fence_put_player(world, REV_WATCH_ME, REV_GRAVE + DVec3::Y * 0.6);
    }
    let file = rev_file(world);
    crate::story::open(world, file);
    case_show(world, None)
}

/// Low across the grave: the dead half out of the earth and reaching, the lantern at its head,
/// the keeper beside it with another, the player at the left.
fn rev_watch_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(2.4, 1.6, 9.2), DVec3::new(-0.2, 0.75, 13.0))
}

/// The keeper's lantern set down at the grave's head for the watch (SHOT-ONLY).
fn rev_watch_lamp(world: &mut World) {
    if named_entity(world, "The watch lantern").is_some() {
        return;
    }
    let at = REV_WATCH_LAMP + DVec3::Y * 0.12;
    world.spawn((
        Name::new("The watch lantern"),
        Transform::from_translation(at),
        MeshRenderer::new(
            Shape::Cuboid {
                size: [0.16, 0.24, 0.16],
            },
            StandardMaterial::hex(CURFEW_LAMP).with_emissive([1.0, 0.66, 0.3], 50.0),
        ),
    ));
    world.spawn((
        Name::new("The watch lantern light"),
        Transform::from_translation(at + DVec3::new(0.0, 0.1, 0.0)),
        engine::render::PointLight {
            color: [1.0, 0.66, 0.34],
            intensity_lm: 900.0,
            range: 10.0,
            radius: 0.05,
        },
    ));
}

/// The morning after (once): nine o'clock, the dead down again; the reeve behind the trestle.
fn rev_after_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        rev_dead_at(world, DVec3::new(142.0, 0.0, 70.0), DVec3::ZERO, 300.0);
        for name in [
            "Mother Agnet's hand lantern",
            "Mother Agnet's hand lantern light",
            "The watch lantern",
            "The watch lantern light",
        ] {
            if let Some(e) = named_entity(world, name) {
                world.entity_mut(e).despawn();
            }
        }
        rev_walking(world, None);
        let day = REV_DAY as f64 + 1.0;
        purge_pass_until(world, day * 24.0 + 9.0);
        word_sky(world, 9.0);
        stranger_put(world, "Mother Agnet", REV_AGNET, REV_GRAVE);
        stranger_put(world, "Aldous Penn", ARMS_REEVE, ARMS_TRESTLE);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    rev_talk(world, "Aldous Penn", DVec3::new(6.5, 0.6, 0.35))
}

/// Noon (once): the grave opened, the keeper beside it and Ama at its foot, the player by.
/// The story opens it (the barks are its). Before this round: noon at the graves, nobody.
fn rev_noon(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        if !case_before(world) {
            rev_open_grave(world);
        }
        stranger_put(world, "Mother Agnet", REV_NOON_AGNET, REV_GRAVE);
        stranger_put(world, "Ama Brisk", REV_NOON_AMA, REV_GRAVE);
        fence_put_player(world, REV_NOON_ME, REV_GRAVE + DVec3::Y * 0.4);
        let day = rev_state(world)["opening"]["day"]
            .as_f64()
            .unwrap_or(REV_DAY as f64 + 1.0);
        purge_pass_until(world, day * 24.0 + 12.02);
        word_sky(world, 12.0);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, None)
}

/// From above the grave's north-east corner: into the opened grave, the keeper across it, Ama
/// at its foot.
fn rev_noon_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(2.3, 2.6, 10.3), DVec3::new(-0.35, 0.35, 13.2))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script revenant` (`revenant_before`):
/// round 69, the dead who walk, in the law market's yard with the shrine and its graves (R68's,
/// SHOT-ONLY) and Hob Brisk's new grave by them; the yard's limewashed cottage stands for the
/// bakery. The first night the dead come to the bakery door and call Ama by name; in the
/// morning Ama cries out and tells of the weight on the bed, and the keeper of the dead dying
/// unshriven and the old way to lay them. The next night the keeper watches the grave with the
/// player; the dead rise, the keeper conjures them in God's name, and they confess the
/// merestone moved into Ostrow's barley. The reeve sets it back; at noon the keeper opens the
/// grave and lays an absolution on the corpse's breast. Before this round the same places and
/// hours have none of it.
pub fn rev_shots(dir: String, before: bool) -> ShotScript {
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
            arms_folk(world, editor);
            offices_folk(world, editor);
            rev_folk(world, editor, before);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            necro_props(world, true);
            if !before {
                rev_grave_props(world);
            }
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 23.33;
        let day = REV_DAY - 1;
        word_sky(world, 20.9);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 84.0 - day as f64,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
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
        // Received at an earlier court, Imke Dunmore answering for them, and sworn into their
        // tithing (SHOT-ONLY: R59's reception and R66's oath as done).
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 30.0 * 24.0 + 16.0,
                host_h: 32.0 * 24.0 + 19.0,
                received: true,
                received_h: 33.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        for q in [
            "story.stranger",
            "story.bones",
            "story.sick",
            "story.wounds",
            "story.necromancer",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "at", "square": at(FAIR_CROSS), "court": at(WOUNDS_COURT),
                   "hold": at(WOUNDS_HELD)}),
        ] {
            let _ = call_api(world, "story.arms", args);
        }
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "swear", "pledge": "Imke Dunmore"}),
        ] {
            let _ = call_api(world, "story.offices", args);
        }
        curfew_places(world, true);
        // Buried today: the first night walked is this one; the story kept still till the
        // first look.
        let _ = call_api(
            world,
            "story.revenant",
            json!({"act": "begin", "day": day as i64}),
        );
        rev_places(world, true);
        // The barrow's digger keeps to round 68's shots: no nights dug, no signs to tell.
        let _ = call_api(
            world,
            "story.necromancer",
            json!({"act": "begin", "day": day as i64 + 30}),
        );
        fence_put_player(world, REV_LANE_ME, REV_DOOR + DVec3::Y * 0.6);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        rev_before_moments()
    } else {
        rev_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(7.9, 1.75, 9.4), DVec3::new(2.5, 0.95, 5.45)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..6400 {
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

/// The dead who walk shots' moments (round 69).
fn rev_moments() -> Vec<LiveMoment> {
    vec![
        // The first night: at the bakery door.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && rev_first_night(w),
            camera: rev_door_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Ama Brisk. It's cold down there"]) && case_mark(w))
                    || case_since(w) > 30.0
            },
            camera: rev_door_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_00_its_cold_down_there",
            when: |w| case_since(w) > 0.8,
            camera: rev_door_view,
            layout: story_layout,
        },
        // The morning: Ama's cry.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.5 && rev_morning(w),
            camera: rev_bakery_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["It was Hob Brisk! On the bed"]) && case_mark(w))
                    || case_since(w) > 25.0
            },
            camera: rev_bakery_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_01_on_the_bed_on_top_of_me",
            when: |w| case_since(w) > 0.8,
            camera: rev_bakery_view,
            layout: story_layout,
        },
        // Ama's tale.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && rev_talk(w, "Ama Brisk", REV_AT_DOOR),
            camera: rev_bakery_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "You look like you haven't slept.", None))
                    || case_since(w) > 25.0
            },
            camera: rev_bakery_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_02_it_had_hobs_hands",
            when: |w| stranger_said(w, "It smelled of the grave", 16.0) && case_since(w) > 1.0,
            camera: rev_bakery_view,
            layout: story_layout,
        },
        // The keeper at the new grave.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && rev_to_agnet(w),
            camera: rev_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Do the dead walk, Mother?", None))
                    || case_since(w) > 25.0
            },
            camera: rev_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_03_no_shrift_no_last_word",
            when: |w| stranger_said(w, "Hob Brisk fell off", 16.0) && case_since(w) > 1.0,
            camera: rev_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && rev_to_agnet(w),
            camera: rev_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "How do we lay them, then?", None))
                    || case_since(w) > 25.0
            },
            camera: rev_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_04_watch_the_grave_with_me",
            when: |w| stranger_said(w, "Come to the graves", 16.0) && case_since(w) > 1.0,
            camera: rev_grave_view,
            layout: story_layout,
        },
        // The watch: the dead rise and are conjured.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.5 && rev_watch_night(w),
            camera: rev_watch_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Hob Brisk! Stand, in the name of God"]) && case_mark(w))
                    || case_since(w) > 25.0
            },
            camera: rev_watch_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_05_stand_in_the_name_of_god",
            when: |w| case_since(w) > 0.6,
            camera: rev_watch_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_06_nobody_comes",
            when: |w| {
                offices_hush(w);
                case_options(w)
            },
            camera: rev_watch_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                case_choose(w, "What holds you out of the grave?", None) || case_since(w) > 25.0
            },
            camera: rev_watch_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_07_i_moved_the_merestone",
            when: |w| stranger_said(w, "I moved the merestone", 16.0) && case_since(w) > 1.2,
            camera: rev_watch_view,
            layout: story_layout,
        },
        // The reeve sets the stone back.
        LiveMoment {
            name: "",
            when: |w| {
                stranger_said(w, "Tell Aldous Penn.", 20.0)
                    && case_since(w) > 2.0
                    && rev_after_morning(w)
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "The dead confessed to a wrong.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_08_nine_years_of_barley",
            when: |w| stranger_said(w, "A merestone moved", 16.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // The keeper: noon today.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && rev_to_agnet(w),
            camera: rev_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "The stone is back where it stood.", None))
                    || case_since(w) > 25.0
            },
            camera: rev_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_09_we_open_the_grave_at_noon",
            when: |w| stranger_said(w, "We open the grave", 16.0) && case_since(w) > 1.0,
            camera: rev_grave_view,
            layout: story_layout,
        },
        // Noon: laid.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && rev_noon(w),
            camera: rev_noon_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Hob Brisk, the stone is back"]) && rev_absolution(w))
                    || case_since(w) > 40.0
            },
            camera: rev_noon_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_10_here_is_your_absolution",
            when: |w| case_since(w) > 0.8,
            camera: rev_noon_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                ((arms_barked(w, &["Sleep now. Sleep."]) && case_mark(w)) || case_since(w) > 25.0)
                    && case_show(w, Some("revenant"))
            },
            camera: rev_noon_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69_11_sleep_now",
            when: |w| case_since(w) > 1.0,
            camera: rev_noon_view,
            layout: story_layout,
        },
    ]
}

/// The same places and hours before this round: the lane empty at night, Ama with nothing to
/// cry, the keeper with nothing to tell, the graves quiet by night and at noon.
fn rev_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && rev_first_night(w),
            camera: rev_door_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69b_00_the_lane_empty",
            when: |w| case_since(w) > 12.0,
            camera: rev_door_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && rev_morning(w),
            camera: rev_bakery_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69b_01_a_quiet_morning",
            when: |w| case_since(w) > 12.0,
            camera: rev_bakery_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && rev_to_agnet(w),
            camera: rev_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69b_02_nothing_to_tell",
            when: |w| standing_greeted(w) && case_since(w) > 3.0,
            camera: rev_grave_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && rev_watch_night(w),
            camera: rev_watch_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69b_03_the_graves_quiet",
            when: |w| case_since(w) > 10.0,
            camera: rev_watch_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && rev_noon(w),
            camera: rev_noon_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r69b_04_noon_nobody",
            when: |w| case_since(w) > 12.0,
            camera: rev_noon_view,
            layout: story_layout,
        },
    ]
}

// ------------------------------------------------------------------------------------------
// Round 70: the constable's staff (constable.rs). The view of frankpledge names the player
// constable after a year at the ale; the watch at the cross with lanterns; a penny a house for
// new stocks; the hue at the greengrocer's board; the purse in the bean rows; the word to the
// reeve; the presentments at the next view.

const CON_YARN: &str = "dialogue/shared/constable.yarn";
/// The watch at the cross by night, the player coming across the yard to them.
const CON_WATCH_A: DVec3 = DVec3::new(3.85, 0.0, -0.25);
const CON_WATCH_B: DVec3 = DVec3::new(5.35, 0.0, -0.05);
const CON_WATCH_ME: DVec3 = DVec3::new(6.9, 0.6, 2.9);
/// The stocks (SHOT-ONLY), between the cross and the pillory, facing the yard.
const CON_STOCKS: DVec3 = DVec3::new(5.9, 0.0, -3.2);
/// Hild Saddler's board of greens (SHOT-ONLY) north-east of the bakery: Hild behind it, Bee
/// Lowe before it, the player across the yard.
const CON_BOARD: DVec3 = DVec3::new(4.7, 0.0, 7.0);
const CON_HILD: DVec3 = DVec3::new(4.75, 0.0, 7.75);
const CON_BEE: DVec3 = DVec3::new(4.2, 0.0, 6.15);
const CON_HUE_ME: DVec3 = DVec3::new(7.4, 0.6, 4.3);
const CON_BY_BEE: DVec3 = DVec3::new(5.2, 0.6, 5.3);
/// The bean rows (SHOT-ONLY) beyond the board, the purse trodden in at the foot of the first
/// row, Cobb Marsh hoeing there.
const CON_BEANS_Z: [f64; 3] = [9.2, 9.95, 10.7];
const CON_BEANS_X: (f64, f64) = (5.6, 8.8);
const CON_PURSE: DVec3 = DVec3::new(6.65, 0.03, 8.95);
const CON_COBB: DVec3 = DVec3::new(8.4, 0.0, 8.35);
const CON_ASK_ME: DVec3 = DVec3::new(9.5, 0.6, 7.55);
const CON_FOUND_ME: DVec3 = DVec3::new(5.9, 0.6, 8.3);
/// Cobb beyond the purse when it is found, clear of the camera's line to it.
const CON_COBB_FOUND: DVec3 = DVec3::new(8.3, 0.0, 9.1);
/// Where the neighbours are when the hue goes up (they turn out to the board).
const CON_FOLLOW: [(&str, DVec3); 4] = [
    ("Orm Saddler", DVec3::new(9.4, 0.0, 10.6)),
    ("Brannoc Tull", DVec3::new(10.6, 0.0, 5.6)),
    ("Corin Wainer", DVec3::new(0.2, 0.0, 9.2)),
    ("Gerda Lowe", OFFICES_GERDA),
];
/// The folk the yard lacks (talkers with stand-in bodies), parked off-shot.
const CON_FOLK: [(&str, &str, u32); 5] = [
    ("Brannoc Tull", "potter", 0x7a5a44),
    ("Corin Wainer", "carpenter", 0x6a5a3a),
    ("Bee Lowe", "laundress", 0xb8a07a),
    ("Hild Saddler", "greengrocer", 0x6a7a3a),
    ("Cobb Marsh", "field hand", 0x5a5a4a),
];
const CON_VIEW_DAY: u64 = 33;
const CON_NEXT_VIEW: u64 = 61;
const CON_GREEN: u32 = 0x4f7a2e;

fn con_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in CON_FOLK.iter().enumerate() {
        if named_entity(world, name).is_some() {
            continue;
        }
        let feet = DVec3::new(150.0 + 2.0 * i as f64, 0.0, 70.0);
        let e = editor::spawn_with(
            world,
            editor,
            (*name).into(),
            vec![("Talk", json!({"tags": [tag]}))],
            Transform::from_translation(feet),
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
                StandardMaterial::hex(*hex),
            ),
            ChildOf(e),
        ));
    }
}

/// The stocks (SHOT-ONLY): split and leaning before the constable's year (`whole` false), new
/// oak once the wright has been paid.
fn con_stocks(world: &mut World, whole: bool) {
    use engine::render::MaterialPreset;
    arms_despawn(world, "The stocks");
    let old = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let new = StandardMaterial::hex(0xb08a5a).with_roughness(0.7);
    let wood = if whole { new } else { old };
    let iron = StandardMaterial::hex(0x3a3a3e).with_metallic(0.8);
    let c = CON_STOCKS;
    let one = Vec3::ONE;
    let cuboid = |x: f64, y: f64, z: f64| Shape::Cuboid {
        size: [x as f32, y as f32, z as f32],
    };
    // The sill and the two posts.
    necro_part(
        world,
        "The stocks sill",
        c + DVec3::new(0.0, 0.08, 0.0),
        Quat::IDENTITY,
        one,
        cuboid(1.9, 0.16, 0.36),
        wood,
    );
    for (k, side) in [-0.85f64, 0.85].into_iter().enumerate() {
        let lean = if whole || k == 0 {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_z(-0.32)
        };
        let dx = if whole || k == 0 { 0.0 } else { 0.14 };
        necro_part(
            world,
            "The stocks post",
            c + DVec3::new(side + dx, 0.55, 0.0),
            lean,
            one,
            cuboid(0.16, 0.95, 0.2),
            wood,
        );
    }
    if whole {
        // The two boards, the ankle holes cut between them (dark), the hasp.
        necro_part(
            world,
            "The stocks lower board",
            c + DVec3::new(0.0, 0.36, 0.0),
            Quat::IDENTITY,
            one,
            cuboid(1.56, 0.2, 0.09),
            wood,
        );
        necro_part(
            world,
            "The stocks upper board",
            c + DVec3::new(0.0, 0.62, 0.0),
            Quat::IDENTITY,
            one,
            cuboid(1.56, 0.26, 0.09),
            wood,
        );
        for k in 0..4 {
            necro_part(
                world,
                "The stocks hole",
                c + DVec3::new(-0.6 + k as f64 * 0.4, 0.47, 0.0),
                Quat::IDENTITY,
                one,
                cuboid(0.13, 0.11, 0.1),
                StandardMaterial::hex(0x1a1410),
            );
        }
        necro_part(
            world,
            "The stocks hasp",
            c + DVec3::new(0.74, 0.52, 0.05),
            Quat::IDENTITY,
            one,
            cuboid(0.05, 0.26, 0.02),
            iron,
        );
    } else {
        // The board split: one half on the ground, the other hanging.
        necro_part(
            world,
            "The stocks board, split",
            c + DVec3::new(-0.35, 0.5, 0.0),
            Quat::from_rotation_z(0.12),
            one,
            cuboid(0.8, 0.24, 0.09),
            wood,
        );
        necro_part(
            world,
            "The stocks board, fallen",
            c + DVec3::new(0.45, 0.06, 0.32),
            Quat::from_rotation_y(0.5) * Quat::from_rotation_x(1.5),
            one,
            cuboid(0.75, 0.24, 0.09),
            wood,
        );
    }
}

/// Hild Saddler's board (SHOT-ONLY): a trestle of greens, onions and a basket of beans.
fn con_board(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "The greengrocer's board").is_some() {
        return;
    }
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let c = CON_BOARD;
    let one = Vec3::ONE;
    necro_part(
        world,
        "The greengrocer's board",
        c + DVec3::new(0.0, 0.74, 0.0),
        Quat::IDENTITY,
        one,
        Shape::Cuboid {
            size: [1.6, 0.06, 0.7],
        },
        wood,
    );
    for (dx, dz) in [(-0.7, -0.28), (0.7, -0.28), (-0.7, 0.28), (0.7, 0.28)] {
        necro_part(
            world,
            "The greengrocer's board leg",
            c + DVec3::new(dx, 0.36, dz),
            Quat::IDENTITY,
            one,
            Shape::Cuboid {
                size: [0.06, 0.72, 0.06],
            },
            wood,
        );
    }
    let green = StandardMaterial::hex(CON_GREEN).with_roughness(0.9);
    let onion = StandardMaterial::hex(0xd8c39a).with_roughness(0.6);
    let leek = StandardMaterial::hex(0x8fb070).with_roughness(0.8);
    for k in 0..5 {
        necro_part(
            world,
            "A cabbage",
            c + DVec3::new(-0.6 + k as f64 * 0.12, 0.86, -0.1 + (k % 2) as f64 * 0.16),
            Quat::IDENTITY,
            Vec3::splat(0.1),
            Shape::Sphere {
                radius: 1.0,
                segments: 12,
            },
            green,
        );
    }
    for k in 0..7 {
        necro_part(
            world,
            "An onion",
            c + DVec3::new(
                0.05 + (k % 4) as f64 * 0.09,
                0.8,
                -0.12 + (k / 4) as f64 * 0.12,
            ),
            Quat::IDENTITY,
            Vec3::splat(0.045),
            Shape::Sphere {
                radius: 1.0,
                segments: 10,
            },
            onion,
        );
    }
    for k in 0..4 {
        necro_part(
            world,
            "A leek",
            c + DVec3::new(0.52, 0.8, -0.2 + k as f64 * 0.1),
            Quat::from_rotation_z(1.5),
            Vec3::ONE,
            Shape::Capsule {
                radius: 0.025,
                height: 0.36,
                segments: 0,
            },
            leek,
        );
    }
}

/// The bean rows (SHOT-ONLY): three rows of hazel poles with the vines up them, earth between.
fn con_beans(world: &mut World) {
    if named_entity(world, "The bean rows' earth").is_some() {
        return;
    }
    let earth = StandardMaterial::hex(0x4a3a2a).with_roughness(1.0);
    let pole = StandardMaterial::hex(0x7a6648).with_roughness(0.9);
    let leaf = StandardMaterial::hex(0x3f6a26).with_roughness(0.85);
    let pale = StandardMaterial::hex(0x6a9a3a).with_roughness(0.8);
    let (x0, x1) = CON_BEANS_X;
    let mid = DVec3::new((x0 + x1) * 0.5, 0.01, CON_BEANS_Z[1]);
    necro_part(
        world,
        "The bean rows' earth",
        mid,
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cuboid {
            size: [(x1 - x0 + 0.6) as f32, 0.02, 2.3],
        },
        earth,
    );
    for z in CON_BEANS_Z {
        let mut x = x0;
        let mut k = 0;
        while x <= x1 + 1e-6 {
            let lean = Quat::from_rotation_z(if k % 2 == 0 { 0.06 } else { -0.06 });
            necro_part(
                world,
                "A bean pole",
                DVec3::new(x, 0.85, z),
                lean,
                Vec3::ONE,
                Shape::Cuboid {
                    size: [0.035, 1.7, 0.035],
                },
                pole,
            );
            for j in 0..7 {
                let y = 0.25 + j as f64 * 0.2;
                let side = if (j + k) % 2 == 0 { 1.0 } else { -1.0 };
                necro_part(
                    world,
                    "Bean leaves",
                    DVec3::new(
                        x + side * 0.05,
                        y,
                        z + 0.04 * ((j * 3 + k) % 3) as f64 - 0.04,
                    ),
                    Quat::from_rotation_y((j * 7 + k) as f32)
                        * Quat::from_rotation_z(side as f32 * 0.5),
                    Vec3::new(0.075, 0.035, 0.065),
                    Shape::Sphere {
                        radius: 1.0,
                        segments: 10,
                    },
                    if j % 3 == 0 { pale } else { leaf },
                );
            }
            if k % 3 == 1 {
                // A pod or two hanging.
                necro_part(
                    world,
                    "A bean pod",
                    DVec3::new(x + 0.07, 0.75, z + 0.05),
                    Quat::from_rotation_z(0.2),
                    Vec3::ONE,
                    Shape::Capsule {
                        radius: 0.012,
                        height: 0.14,
                        segments: 0,
                    },
                    pale,
                );
            }
            x += 0.4;
            k += 1;
        }
    }
}

/// The purse trodden in between the rows (SHOT-ONLY), once found.
fn con_purse(world: &mut World) {
    if named_entity(world, "Hild's purse").is_some() {
        return;
    }
    necro_part(
        world,
        "Hild's purse",
        CON_PURSE,
        Quat::from_rotation_y(0.6),
        Vec3::new(0.12, 0.06, 0.09),
        Shape::Sphere {
            radius: 1.0,
            segments: 12,
        },
        StandardMaterial::hex(0x6a3a22).with_roughness(0.7),
    );
    necro_part(
        world,
        "Hild's purse string",
        CON_PURSE + DVec3::new(0.0, 0.07, 0.0),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cuboid {
            size: [0.05, 0.03, 0.05],
        },
        StandardMaterial::hex(0x3a2a1a),
    );
}

fn con_state(world: &mut World) -> Value {
    call_api(world, "story.constable", json!({})).unwrap_or_default()
}

/// The story's constable going, its places the yard's (SHOT-ONLY).
fn con_places(world: &mut World) {
    let at = |v: DVec3| json!([v.x, v.y, v.z]);
    let _ = call_api(
        world,
        "story.constable",
        json!({"act": "at", "watch": at(FAIR_CROSS), "hue": at(CON_BOARD),
               "lies": at(CON_PURSE)}),
    );
}

fn con_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        CON_YARN
    }
}

/// The shots' talk with `who`, the player put at `me` before them.
fn con_talk(world: &mut World, who: &str, me: DVec3) -> bool {
    let Some(at) = bones_at(world, who) else {
        return false;
    };
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    fence_put_player(world, me, at);
    let file = con_file(world);
    fence_talk(world, who, file);
    world.resource_mut::<OfficesShot>().with = who.into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The view day: the tithings before the trestle (as the offices shots), the constable's
/// places given, the story's offices going.
fn con_view_day(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_row(world);
        let file = if case_before(world) {
            OFFICES_YARN
        } else {
            CON_YARN
        };
        crate::story::open(world, file);
        con_places(world);
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "quiet", "quiet": false}),
        );
        purge_pass_to(world, 13.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    offices_row(world);
    case_show(world, None)
}

/// The reeve's talk at the trestle (the reeve put back behind it first).
fn con_to_reeve(world: &mut World) -> bool {
    stranger_put(
        world,
        "Aldous Penn",
        ARMS_REEVE,
        ARMS_TRESTLE + DVec3::Z * 2.0,
    );
    offices_keep(world, &["Aldous Penn"]);
    con_talk(world, "Aldous Penn", DVec3::new(6.5, 0.6, 0.35))
}

/// The view over (once): the offices kept still till the next view; Cobb Marsh at the bean
/// rows, the player by them, the afternoon.
fn con_to_cobb(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        // The view closed (SHOT-ONLY: its farewell skipped with the afternoon jumped to).
        let _ = call_api(world, "story.offices", json!({"act": "end"}));
        if let Some(mut o) = world.get_resource_mut::<engine_script::offices::Offices>() {
            o.queue.clear();
        }
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "quiet", "quiet": true}),
        );
        offices_hush(world);
        purge_pass_until(world, CON_VIEW_DAY as f64 * 24.0 + 15.5);
        let keep = ["Cobb Marsh", "Hild Saddler", "Aldous Penn"];
        necro_park(world, &keep);
        stranger_put(world, "Cobb Marsh", CON_COBB, CON_ASK_ME);
        stranger_put(world, "Hild Saddler", CON_HILD, CON_BOARD);
        stranger_put(world, "Aldous Penn", ARMS_REEVE, ARMS_TRESTLE);
        offices_keep(world, &keep);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    con_talk(world, "Cobb Marsh", CON_ASK_ME)
}

/// The night (once): twenty past eleven, after the bell; the two told stand at the cross with
/// lanterns, the player coming across the yard to them (SHOT-ONLY: Brannoc Tull told off-shot
/// as Cobb was; their walk to the cross skipped). Before this round: the cross empty.
fn con_night(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static DARK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        let _ = call_api(
            world,
            "story.constable",
            json!({"act": "set_watch", "who": "Brannoc Tull"}),
        );
        // Held back across the yard while the eye gets used to the dark.
        fence_put_player(world, DVec3::new(11.5, 0.6, 9.5), FAIR_CROSS);
        purge_pass_until(world, CON_VIEW_DAY as f64 * 24.0 + 23.33);
        word_sky(world, 23.33);
        let keep = ["Cobb Marsh", "Brannoc Tull"];
        necro_park(world, &keep);
        if case_before(world) {
            necro_park(world, &[]);
        } else {
            stranger_put(world, "Cobb Marsh", CON_WATCH_A, CON_WATCH_ME);
            stranger_put(world, "Brannoc Tull", CON_WATCH_B, CON_WATCH_ME);
            curfew_hand_lantern(world, "Cobb Marsh");
            curfew_hand_lantern(world, "Brannoc Tull");
        }
        curfew_lantern(
            world,
            "The cross lantern",
            FAIR_CROSS + DVec3::new(0.0, 2.1, 0.25),
            420.0,
        );
        DARK.store(40, std::sync::atomic::Ordering::SeqCst);
        return false;
    }
    let left = DARK.load(std::sync::atomic::Ordering::SeqCst);
    if left > 0 {
        DARK.store(left - 1, std::sync::atomic::Ordering::SeqCst);
        if left == 1 {
            offices_keep(world, &["Cobb Marsh", "Brannoc Tull"]);
            if !case_before(world) {
                stranger_put(world, "Cobb Marsh", CON_WATCH_A, CON_WATCH_ME);
                stranger_put(world, "Brannoc Tull", CON_WATCH_B, CON_WATCH_ME);
            }
            fence_put_player(world, CON_WATCH_ME, FAIR_CROSS + DVec3::Y * 0.6);
            stranger_settle(world);
        }
        return false;
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, None)
}

/// Across the yard to the cross at night: the two of the watch with their lanterns, the
/// cross's lantern above, the stocks split behind.
fn con_night_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(8.9, 1.85, 4.6), DVec3::new(4.8, 0.85, -0.9))
}

/// The morning (once): the watch home, their lanterns out; Garr Holm at the anvil, the
/// player before them.
fn con_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        arms_despawn(world, "Cobb Marsh's hand lantern");
        arms_despawn(world, "Brannoc Tull's hand lantern");
        arms_despawn(world, "The cross lantern");
        purge_pass_until(world, (CON_VIEW_DAY + 1) as f64 * 24.0 + 8.6);
        word_sky(world, 8.6);
        let keep = ["Garr Holm", "Gerda Lowe", "Aldous Penn"];
        necro_park(world, &keep);
        stranger_put(world, "Garr Holm", WOUNDS_GARR, WOUNDS_AT_ANVIL);
        stranger_put(world, "Gerda Lowe", OFFICES_GERDA, OFFICES_BY_GERDA);
        stranger_put(world, "Aldous Penn", ARMS_REEVE, ARMS_TRESTLE);
        offices_keep(world, &keep);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    con_talk(world, "Garr Holm", WOUNDS_AT_ANVIL)
}

fn con_to_gerda(world: &mut World) -> bool {
    con_talk(world, "Gerda Lowe", OFFICES_BY_GERDA)
}

/// The rest of the pennies (SHOT-ONLY: asked off-shot), the wright paid, Tobb Lowe told for
/// tonight; the neighbours about their work and the player near the board before ten.
fn con_before_hue(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        for who in [
            "Brannoc Tull",
            "Corin Wainer",
            "Fenwick Marsh",
            "Orm Saddler",
            "Harl Brand",
        ] {
            let _ = call_api(
                world,
                "story.constable",
                json!({"act": "penny", "who": who}),
            );
        }
        for args in [
            json!({"act": "wright"}),
            json!({"act": "set_watch", "who": "Tobb Lowe"}),
        ] {
            let _ = call_api(world, "story.constable", args);
        }
        let mut keep = vec!["Hild Saddler", "Bee Lowe", "Cobb Marsh", "Garr Holm"];
        keep.extend(CON_FOLLOW.iter().map(|f| f.0));
        necro_park(world, &keep);
        stranger_put(world, "Hild Saddler", CON_HILD, CON_BEE);
        stranger_put(world, "Bee Lowe", CON_BEE, CON_HILD);
        stranger_put(world, "Cobb Marsh", CON_COBB, CON_BOARD);
        stranger_put(world, "Garr Holm", WOUNDS_GARR, LODGE_ANVIL);
        for (who, at) in CON_FOLLOW {
            stranger_put(world, who, at, CON_BOARD);
        }
        offices_keep(world, &keep);
        fence_put_player(world, CON_HUE_ME, CON_BOARD + DVec3::Y * 0.6);
        purge_pass_until(world, (CON_VIEW_DAY + 1) as f64 * 24.0 + 9.95);
        word_sky(world, 9.95);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    case_show(world, None)
}

/// Ten o'clock: the hue (the story raises it at its hour; the clock in the shots stands
/// still, so it is moved on).
fn con_ten(world: &mut World) -> bool {
    purge_pass_until(world, (CON_VIEW_DAY + 1) as f64 * 24.0 + 10.02);
    case_mark(world)
}

/// The yard from the south-east toward the board: Hild behind it, Bee before it, the
/// neighbours coming.
fn con_hue_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(9.4, 2.4, 2.6), DVec3::new(4.9, 0.8, 7.2))
}

fn con_to_bee(world: &mut World) -> bool {
    con_talk(world, "Bee Lowe", CON_BY_BEE)
}

fn con_to_cobb_again(world: &mut World) -> bool {
    stranger_put(world, "Cobb Marsh", CON_COBB, CON_ASK_ME);
    offices_keep(world, &["Cobb Marsh"]);
    con_talk(world, "Cobb Marsh", CON_ASK_ME)
}

/// Into the rows: the purse where Cobb points (the story finds it as the player comes near).
fn con_into_rows(world: &mut World) -> bool {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    if !case_before(world) {
        con_purse(world);
    }
    stranger_put(world, "Cobb Marsh", CON_COBB_FOUND, CON_PURSE);
    offices_keep(world, &["Cobb Marsh"]);
    fence_put_player(world, CON_FOUND_ME, CON_PURSE + DVec3::Y * 0.4);
    case_mark(world)
}

/// Low at the foot of the rows: the purse in the dirt, the player beside it, Cobb beyond.
fn con_rows_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(8.6, 1.45, 6.3), DVec3::new(6.7, 0.25, 9.0))
}

/// The next morning (once): the wright's new stocks up at eight.
fn con_stocks_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        purge_pass_until(world, (CON_VIEW_DAY + 2) as f64 * 24.0 + 8.5);
        word_sky(world, 8.5);
        let keep = ["Corin Wainer"];
        necro_park(world, &keep);
        stranger_put(
            world,
            "Corin Wainer",
            CON_STOCKS + DVec3::new(1.1, 0.0, -0.7),
            CON_STOCKS,
        );
        offices_keep(world, &keep);
        fence_put_player(
            world,
            CON_STOCKS + DVec3::new(-1.2, 0.6, 0.6),
            CON_STOCKS + DVec3::Y * 0.5,
        );
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    let mended = con_state(world)["stocks"] == "mended";
    con_stocks(world, mended);
    case_show(world, Some("constable"))
}

/// From the east past the trestle's end: the new stocks, the player beside them, the wright
/// by the pillory.
fn con_stocks_view(_: &mut World) -> (DVec3, DVec3) {
    (
        CON_STOCKS + DVec3::new(3.7, 1.9, 3.0),
        CON_STOCKS + DVec3::new(0.0, 0.45, 0.0),
    )
}

/// The next view of frankpledge (once): four weeks on, the tithings before the trestle again;
/// the story calls on the constable to present.
fn con_next_view(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        offices_row(world);
        let _ = call_api(
            world,
            "story.offices",
            json!({"act": "quiet", "quiet": false}),
        );
        // One jump: a second one this frame would count from the clock before the first
        // lands, and overshoot the view's hours.
        purge_pass_until(world, CON_NEXT_VIEW as f64 * 24.0 + 13.05);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    offices_row(world);
    case_show(world, None)
}

/// The constable's turn at the view: the reeve's talk open (the story starts it), the player
/// at the end of the row.
fn con_presents_view(world: &mut World) -> (DVec3, DVec3) {
    offices_speaker_view(world, "Imke Dunmore")
}

/// The round's shots (`constable`), and the same places before it (`constable_before`).
pub fn con_shots(dir: String, before: bool) -> ShotScript {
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
            arms_folk(world, editor);
            offices_folk(world, editor);
            con_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            con_stocks(world, false);
            con_board(world);
            con_beans(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 12.75;
        let day = CON_VIEW_DAY;
        word_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 84.0 - day as f64,
            ..engine::world::GameClock::at(day, hour)
        });
        standing_stand_in_rpg(world);
        fair_stand_in_rpg(world);
        arms_stand_in_rpg(world);
        world.insert_resource(ArmsStandIn(
            json!({"chits": 30, "with": {}, "confiscated": [], "stacks": []}),
        ));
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
        // Received a year ago, sworn into Imke Dunmore's tithing, and a year's term as
        // ale-taster served and accounted for (SHOT-ONLY: R59's reception and R66's office as
        // done).
        engine_script::stranger::restore(
            world,
            engine_script::stranger::Strangers {
                decided: true,
                stranger: true,
                origin: "lapsed_porter".into(),
                host: "Imke Dunmore".into(),
                how: "third_night".into(),
                since_h: 2.0 * 24.0 + 16.0,
                host_h: 4.0 * 24.0 + 19.0,
                received: true,
                received_h: 5.0 * 24.0 + 12.2,
                ..Default::default()
            },
        );
        for q in [
            "story.stranger",
            "story.bones",
            "story.sick",
            "story.wounds",
            "story.necromancer",
            "story.revenant",
            "story.curfew",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "at", "square": at(FAIR_CROSS), "court": at(WOUNDS_COURT),
                   "hold": at(WOUNDS_HELD)}),
        ] {
            let _ = call_api(world, "story.arms", args);
        }
        for args in [
            json!({"act": "quiet", "quiet": true}),
            json!({"act": "swear", "pledge": "Imke Dunmore"}),
        ] {
            let _ = call_api(world, "story.offices", args);
        }
        if let Some(mut o) = world.get_resource_mut::<engine_script::offices::Offices>() {
            o.terms = 1;
        }
        // The dead and the barrow keep to their own rounds' shots.
        let _ = call_api(
            world,
            "story.revenant",
            json!({"act": "begin", "day": day as i64 + 60}),
        );
        let _ = call_api(
            world,
            "story.necromancer",
            json!({"act": "begin", "day": day as i64 + 60}),
        );
        con_places(world);
        fence_put_player(world, DVec3::new(OFFICES_ME_X, 0.6, 3.0), ARMS_REEVE);
        let now = law_now(world);
        world.insert_resource(LawShot {
            began: Some(now),
            ..Default::default()
        });
        world.insert_resource(StandingShot::default());
        world.insert_resource(OfficesShot::default());
        world.insert_resource(FairShot::default());
        world.insert_resource(CaseShot {
            before,
            panel: None,
            ..Default::default()
        });
    };
    let moments = if before {
        con_before_moments()
    } else {
        con_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(10.6, 3.0, 6.6), DVec3::new(6.2, 0.75, 0.8)),
        Step::Wait(20),
        Step::Do(Box::new(|world: &mut World, ed: &mut Editor| {
            editor::play(world, ed)
        })),
        Step::Wait(6),
        Step::Do(Box::new(go)),
        Step::Wait(4),
    ];
    for _ in 0..7200 {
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

/// The constable's staff shots' moments (round 70).
fn con_moments() -> Vec<LiveMoment> {
    vec![
        // The view: the homage names the player constable.
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && con_view_day(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && offices_tithings(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["And the constable for the year."]) && case_mark(w))
                    || case_since(w) > 60.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_00_the_homage_names_you_constable",
            when: |w| case_since(w) > 1.0,
            camera: offices_view_view,
            layout: story_layout,
        },
        // The staff, at the reeve's trestle.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 3.0 && con_to_reeve(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "About the constable's staff", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_01_serve_or_be_excused",
            when: |w| case_options(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Give me the staff.", None) || case_since(w) > 25.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_02_the_staff",
            when: |w| {
                stranger_said(w, "The stocks are broken.", 16.0)
                    && case_since(w) > 1.0
                    && case_show(w, Some("constable"))
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        // The watch: Cobb told.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && con_to_cobb(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "You're on the watch tonight.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_03_on_the_watch_tonight",
            when: |w| stranger_said(w, "Tonight? Right.", 16.0) && case_since(w) > 1.2,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // The night: the watch at the cross.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && con_night(w),
            camera: con_night_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Evening, constable."]) && case_mark(w)) || case_since(w) > 30.0
            },
            camera: con_night_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_04_the_watch_at_the_cross",
            when: |w| case_since(w) > 0.8,
            camera: con_night_view,
            layout: story_layout,
        },
        // A penny a house.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && con_morning(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "A penny for the stocks.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_05_a_penny_for_the_stocks",
            when: |w| stranger_said(w, "There. Mind it goes on oak", 16.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && con_to_gerda(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "A penny for the stocks.", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_06_present_me_if_you_like",
            when: |w| stranger_said(w, "No. Present me if you like.", 16.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        // The hue.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && con_before_hue(w),
            camera: con_hue_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && con_ten(w),
            camera: con_hue_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| (arms_barked(w, &["Thief! Thief!"]) && case_mark(w)) || case_since(w) > 30.0,
            camera: con_hue_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_07_thief_thief",
            when: |w| case_since(w) > 2.4,
            camera: con_hue_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && con_to_bee(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Did you take it?", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_08_i_never_touched_it",
            when: |w| stranger_said(w, "Search me.", 16.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && con_to_cobb_again(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "Did you see anything this morning?", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_09_stopped_in_the_bean_rows",
            when: |w| stranger_said(w, "Only Hild Saddler", 16.0) && case_since(w) > 1.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && con_into_rows(w),
            camera: con_rows_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["Here, constable! In the bean rows"]) && case_mark(w))
                    || case_since(w) > 30.0
            },
            camera: con_rows_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_10_in_the_bean_rows",
            when: |w| case_since(w) > 0.8,
            camera: con_rows_view,
            layout: story_layout,
        },
        // The word to the reeve.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && con_to_reeve(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (standing_greeted(w) && case_choose(w, "About the hue", None))
                    || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_options(w) && case_choose(w, "Unjustly.", None)) || case_since(w) > 25.0
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_11_raised_unjustly",
            when: |w| {
                stranger_said(w, "Then Hild Saddler is in mercy", 16.0)
                    && case_since(w) > 1.0
                    && case_show(w, Some("constable"))
            },
            camera: offices_talk_view,
            layout: story_layout,
        },
        // The new stocks.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.5 && con_stocks_morning(w),
            camera: con_stocks_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_12_new_stocks",
            when: |w| case_since(w) > 3.0,
            camera: con_stocks_view,
            layout: story_layout,
        },
        // The next view: the presentments.
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && con_next_view(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && offices_tithings(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["The constable. "]) && case_mark(w)) || case_since(w) > 60.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_13_your_presentments",
            when: |w| (case_options(w) && case_since(w) > 2.5) || case_since(w) > 90.0,
            camera: con_presents_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_choose(w, "Tobb Lowe", None) || case_since(w) > 25.0,
            camera: con_presents_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_options(w) && case_choose(w, "Gerda Lowe", None)) || case_since(w) > 25.0
            },
            camera: con_presents_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (case_options(w) && case_choose(w, "Nothing more.", None)) || case_since(w) > 25.0
            },
            camera: con_presents_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["The jurors present that the constable"]) && case_mark(w))
                    || case_since(w) > 40.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_14_the_jurors_present_the_constable",
            when: |w| case_since(w) > 0.8,
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["That's the constable's year."])
                    && case_show(w, Some("constable")))
                    || case_since(w) > 40.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70_15_the_constables_year",
            when: |w| case_since(w) > 1.0,
            camera: offices_view_view,
            layout: story_layout,
        },
    ]
}

/// The same places and hours before this round: the view names ale-tasters, Cobb has nothing
/// to be told, the cross empty at night, a quiet morning at the board, the bean rows.
fn con_before_moments() -> Vec<LiveMoment> {
    vec![
        LiveMoment {
            name: "",
            when: |w| law_clock(w) > 3.0 && con_view_day(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && offices_tithings(w),
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| {
                (arms_barked(w, &["The homage names the ale-tasters"]) && case_mark(w))
                    || case_since(w) > 60.0
            },
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70b_00_the_homage_names_ale_tasters",
            when: |w| case_since(w) > 1.0,
            camera: offices_view_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 2.0 && con_to_cobb(w),
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70b_01_nothing_to_tell_cobb",
            when: |w| standing_greeted(w) && case_since(w) > 3.0,
            camera: offices_talk_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && con_night(w),
            camera: con_night_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70b_02_the_cross_empty",
            when: |w| case_since(w) > 10.0,
            camera: con_night_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && con_before_hue(w),
            camera: con_hue_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && con_ten(w),
            camera: con_hue_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70b_03_a_quiet_morning_at_the_board",
            when: |w| case_since(w) > 12.0,
            camera: con_hue_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "",
            when: |w| case_since(w) > 1.0 && con_into_rows(w),
            camera: con_rows_view,
            layout: story_layout,
        },
        LiveMoment {
            name: "r70b_04_the_bean_rows",
            when: |w| case_since(w) > 10.0,
            camera: con_rows_view,
            layout: story_layout,
        },
    ]
}
