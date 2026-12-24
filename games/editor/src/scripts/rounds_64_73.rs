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
pub(super) fn wounds_folk(world: &mut World, editor: &mut Editor) {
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
pub(super) fn wounds_places(world: &mut World) {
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
pub(super) struct ArmsStandIn(pub(super) Value);

pub(super) fn arms_stand_in_rpg(world: &mut World) {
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
pub(super) fn arms_folk(world: &mut World, editor: &mut Editor) {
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

pub(super) fn arms_despawn(world: &mut World, prefix: &str) {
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
pub(super) fn arms_tables(world: &mut World) {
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
pub(super) struct OfficesShot {
    pub(super) with: String,
}

/// The brewers the yard lacks (talkers with stand-in bodies), parked off-shot.
pub(super) fn offices_folk(world: &mut World, editor: &mut Editor) {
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
pub(super) fn offices_hush(world: &mut World) {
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
pub(super) fn offices_keep(world: &mut World, who: &[&str]) {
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
pub(super) fn curfew_house(world: &mut World) {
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
pub(super) fn necro_park(world: &mut World, keep: &[&str]) {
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
pub(super) fn necro_part(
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
pub(super) fn rev_bakery_props(world: &mut World) {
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

pub(super) fn con_folk(world: &mut World, editor: &mut Editor) {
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

// ------------------------------------------------------------------------------------------
// Round 71: the shrine ale (shrine_ale.rs). The wardens go round the houses for malt and pence
// and want green boughs for a bower; on Rest day the ale is sold on the green with a garland
// pole, the young crown a King of the ale who carries the box round Halfbell, a penny at the
// butts and the ring, football by the trestles, and at seven the count against the shrine's
// roof.

const SA_YARN: &str = "dialogue/shared/shrine_ale.yarn";
/// The green laid over the yard's open south-east corner (SHOT-ONLY), and its size.
const SA_GREEN: DVec3 = DVec3::new(13.2, 0.0, 14.6);
const SA_GREEN_SIZE: (f64, f64) = (13.4, 11.6);
/// The shrine on the green's west edge, its thatch letting the rain in (SHOT-ONLY); Mother
/// Agnet beside it and the player before her.
pub(super) const SA_SHRINE: DVec3 = DVec3::new(8.4, 0.0, 17.6);
const SA_AGNET_SHRINE: DVec3 = DVec3::new(11.05, 0.0, 16.1);
const SA_AT_SHRINE: DVec3 = DVec3::new(10.0, 0.6, 15.15);
/// The ale's trestle on the green's north edge, the barrels behind it, the wardens.
const SA_TRESTLE: DVec3 = DVec3::new(11.2, 0.0, 11.3);
const SA_AGNET: DVec3 = DVec3::new(10.8, 0.0, 10.55);
const SA_ORM: DVec3 = DVec3::new(12.15, 0.0, 10.6);
const SA_AT_TRESTLE: DVec3 = DVec3::new(11.15, 0.6, 12.45);
/// The bower of green boughs, east, the King's seat under it; where the boughs are brought.
const SA_BOWER: DVec3 = DVec3::new(15.9, 0.0, 12.3);
const SA_KING_AT: DVec3 = DVec3::new(15.75, 0.6, 12.75);
const SA_AGNET_BOUGHS: DVec3 = DVec3::new(14.45, 0.0, 15.6);
const SA_AT_BOUGHS: DVec3 = DVec3::new(13.25, 0.6, 14.75);
/// The garland pole toward the green's south-west, by the shrine (its ribbons clear of the
/// games' sight lines).
const SA_POLE: DVec3 = DVec3::new(11.2, 0.0, 18.6);
/// The butts in the far corner (facing the mark), and the mark the archers shoot from.
const SA_BUTTS: DVec3 = DVec3::new(18.6, 0.0, 19.0);
const SA_MARK: DVec3 = DVec3::new(15.3, 0.0, 16.1);
/// The wrestling ring, west.
const SA_RING: DVec3 = DVec3::new(9.4, 0.0, 14.4);
const SA_RING_R: f64 = 1.9;
/// Where the young kick the bladder, by the trestle's end.
/// The bladder ball in the air between Kit and Pell (a kick caught), and where it lies after.
const SA_BALL: DVec3 = DVec3::new(12.9, 0.55, 12.85);
const SA_BALL_DOWN: DVec3 = DVec3::new(12.55, 0.14, 13.45);
const SA_DAY: u64 = 41;
/// Where the Valley stands on the green on the ale's day (SHOT-ONLY: their walks skipped),
/// and what they face.
const SA_CROWD: [(&str, DVec3, DVec3); 12] = [
    ("Garr Holm", DVec3::new(10.15, 0.0, 12.75), SA_TRESTLE),
    ("Wenna Kell", DVec3::new(12.75, 0.0, 12.6), SA_TRESTLE),
    ("Harl Brand", DVec3::new(10.8, 0.0, 13.95), SA_TRESTLE),
    ("Corin Wainer", DVec3::new(14.1, 0.0, 13.7), SA_POLE),
    ("Imke Dunmore", DVec3::new(15.1, 0.0, 14.3), SA_BOWER),
    ("Gerda Lowe", DVec3::new(8.5, 0.0, 12.2), SA_TRESTLE),
    ("Kit Fenn", DVec3::new(10.2, 0.0, 16.55), SA_POLE),
    ("Pell Wainer", DVec3::new(12.6, 0.0, 16.85), SA_POLE),
    ("Edric Holm", DVec3::new(11.45, 0.0, 16.2), SA_POLE),
    ("Tam Kell", DVec3::new(16.5, 0.0, 16.9), SA_BUTTS),
    ("Ostrow", DVec3::new(8.6, 0.0, 15.6), SA_RING),
    ("Brannoc Tull", DVec3::new(10.3, 0.0, 15.75), SA_RING),
];
/// The folk the yard lacks (talkers with stand-in bodies), parked off-shot.
const SA_FOLK: [(&str, &str, u32); 14] = [
    ("Mother Agnet", "keeper", 0x5a4a6a),
    ("Orm Saddler", "saddler", 0x7a5a3a),
    ("Wenna Kell", "innkeeper", 0x8a5a5a),
    ("Harl Brand", "carter", 0x5a6a7a),
    ("Imke Dunmore", "householder", 0x9a8a6a),
    ("Tam Kell", "archer", 0x4a6a3a),
    ("Pim Hale", "householder", 0x7a6a4a),
    ("Corran Pike", "watch", 0x4a4a5a),
    ("Maddy Croft", "brewer", 0xa07050),
    ("Ostrow", "farmer", 0x6a5a3a),
    ("Kit Fenn", "youth", 0xa04a3a),
    ("Pell Wainer", "youth", 0x3a6aa0),
    ("Edric Holm", "youth", 0xb09a3a),
    ("Brannoc Tull", "potter", 0x7a5a44),
];

pub(super) fn sa_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in SA_FOLK.iter().enumerate() {
        if named_entity(world, name).is_some() {
            continue;
        }
        let feet = DVec3::new(170.0 + 2.0 * i as f64, 0.0, 70.0);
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

/// A rod from `a` to `b` (SHOT-ONLY): a post, a rope, a ribbon, an arrow.
pub(super) fn sa_rod(
    world: &mut World,
    name: &str,
    a: DVec3,
    b: DVec3,
    r: f32,
    m: StandardMaterial,
) {
    let d = b - a;
    let len = d.length().max(1e-3);
    necro_part(
        world,
        name,
        (a + b) * 0.5,
        Quat::from_rotation_arc(Vec3::Y, (d / len).as_vec3()),
        Vec3::ONE,
        Shape::Cylinder {
            radius: r,
            height: len as f32,
            segments: 0,
        },
        m,
    );
}

fn sa_leaf(i: usize) -> StandardMaterial {
    let greens = [0x4a7a2e, 0x5c8a34, 0x3c6a28, 0x6a9a3c, 0x527e30];
    StandardMaterial::hex(greens[i % greens.len()]).with_roughness(0.85)
}

/// The green and the shrine (SHOT-ONLY), there before the ale: grass over the yard's corner, a
/// stone shrine with a cross under a little gabled thatch, a hole torn in its south side.
pub(super) fn sa_props_base(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "The ale's green").is_some() {
        return;
    }
    let grass = StandardMaterial::preset(MaterialPreset::Grass).with_triplanar_world();
    let rock = StandardMaterial::preset(MaterialPreset::Rock).with_triplanar_world();
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let thatch = StandardMaterial::hex(0x8a7448).with_roughness(1.0);
    let one = Vec3::ONE;
    let cube = |x: f64, y: f64, z: f64| Shape::Cuboid {
        size: [x as f32, y as f32, z as f32],
    };
    let (gx, gz) = SA_GREEN_SIZE;
    necro_part(
        world,
        "The ale's green",
        SA_GREEN + DVec3::Y * 0.012,
        Quat::IDENTITY,
        one,
        cube(gx, 0.02, gz),
        grass,
    );
    let s = SA_SHRINE;
    necro_part(
        world,
        "The ale's shrine",
        s + DVec3::Y * 0.6,
        Quat::IDENTITY,
        one,
        cube(0.8, 1.2, 0.55),
        rock,
    );
    necro_part(
        world,
        "The ale's shrine altar",
        s + DVec3::new(0.0, 0.42, -0.42),
        Quat::IDENTITY,
        one,
        cube(0.7, 0.08, 0.3),
        rock,
    );
    // Four corner posts holding the thatch over the stone.
    for (i, (dx, dz)) in [(-0.62, -0.42), (0.62, -0.42), (-0.62, 0.62), (0.62, 0.62)]
        .into_iter()
        .enumerate()
    {
        necro_part(
            world,
            &format!("The ale's shrine post {}", i + 1),
            s + DVec3::new(dx, 0.85, dz),
            Quat::IDENTITY,
            one,
            cube(0.08, 1.7, 0.08),
            wood,
        );
    }
    // The thatch: two halves of three pieces each, the north half's middle piece gone.
    for side in [-1.0f64, 1.0] {
        for k in 0..3 {
            if side < 0.0 && k == 1 {
                continue;
            }
            let x = -0.5 + k as f64 * 0.5;
            necro_part(
                world,
                &format!(
                    "The ale's shrine thatch {}{}",
                    if side > 0.0 { "s" } else { "n" },
                    k
                ),
                s + DVec3::new(x, 1.93, 0.1 + side * 0.36),
                Quat::from_rotation_x(side as f32 * 0.62),
                one,
                cube(0.5, 0.09, 0.86),
                thatch,
            );
        }
    }
    // The torn edge hanging into the hole, and the wet stone under it.
    necro_part(
        world,
        "The ale's shrine thatch, torn",
        s + DVec3::new(0.05, 1.72, -0.38),
        Quat::from_rotation_x(-1.2) * Quat::from_rotation_z(0.3),
        one,
        cube(0.32, 0.05, 0.3),
        thatch,
    );
    necro_part(
        world,
        "The ale's shrine, wet",
        s + DVec3::new(0.0, 0.465, -0.44),
        Quat::IDENTITY,
        one,
        cube(0.4, 0.005, 0.22),
        StandardMaterial::hex(0x2a2a2e).with_roughness(0.15),
    );
    necro_part(
        world,
        "The ale's shrine cross",
        s + DVec3::new(0.0, 1.45, 0.0),
        Quat::IDENTITY,
        one,
        cube(0.07, 0.5, 0.07),
        wood,
    );
    necro_part(
        world,
        "The ale's shrine cross arm",
        s + DVec3::new(0.0, 1.56, 0.0),
        Quat::IDENTITY,
        one,
        cube(0.32, 0.06, 0.07),
        wood,
    );
}

/// The bower of green boughs (SHOT-ONLY): four peeled posts, a roof of leafy boughs heaped on
/// a frame, boughs hanging at the sides, the King's bench under it.
fn sa_bower(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "The bower post 1").is_some() {
        return;
    }
    let bark = StandardMaterial::preset(MaterialPreset::Bark).with_triplanar_world();
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let b = SA_BOWER;
    for (i, (dx, dz)) in [(-1.0, -0.85), (1.0, -0.85), (-1.0, 0.85), (1.0, 0.85)]
        .into_iter()
        .enumerate()
    {
        sa_rod(
            world,
            &format!("The bower post {}", i + 1),
            b + DVec3::new(dx, 0.0, dz),
            b + DVec3::new(dx, 2.35, dz),
            0.06,
            bark,
        );
    }
    for (i, (a, c)) in [
        (DVec3::new(-1.0, 2.3, -0.85), DVec3::new(1.0, 2.3, -0.85)),
        (DVec3::new(-1.0, 2.3, 0.85), DVec3::new(1.0, 2.3, 0.85)),
        (DVec3::new(-1.0, 2.3, -0.85), DVec3::new(-1.0, 2.3, 0.85)),
        (DVec3::new(1.0, 2.3, -0.85), DVec3::new(1.0, 2.3, 0.85)),
    ]
    .into_iter()
    .enumerate()
    {
        sa_rod(
            world,
            &format!("The bower rail {}", i + 1),
            b + a,
            b + c,
            0.045,
            bark,
        );
    }
    // The boughs heaped on the roof: clumps of leaves, uneven, overhanging the rails.
    let mut n = 0;
    for ix in 0..7 {
        for iz in 0..5 {
            let h = (ix * 7 + iz * 13) % 11;
            let x = -1.15 + ix as f64 * 0.38 + (h % 3) as f64 * 0.05;
            let z = -1.0 + iz as f64 * 0.5 + (h % 4) as f64 * 0.04;
            let r = 0.26 + (h % 5) as f64 * 0.035;
            necro_part(
                world,
                &format!("The bower's boughs {n}"),
                b + DVec3::new(x, 2.38 + (h % 4) as f64 * 0.05, z),
                Quat::from_rotation_y(h as f32 * 0.9) * Quat::from_rotation_x(0.2),
                Vec3::new(r as f32 * 1.15, r as f32 * 0.7, r as f32),
                Shape::Sphere {
                    radius: 1.0,
                    segments: 14,
                },
                sa_leaf(h),
            );
            n += 1;
        }
    }
    // Boughs hanging over the rails at the back and the sides, lighter at the tips.
    for (i, (dx, dz)) in [
        (-0.75, -0.98),
        (-0.1, -1.0),
        (0.6, -0.97),
        (-1.12, -0.45),
        (-1.12, 0.35),
        (1.12, -0.35),
        (1.12, 0.45),
    ]
    .into_iter()
    .enumerate()
    {
        let k = i as f64;
        necro_part(
            world,
            &format!("The bower's hanging bough {}", i + 1),
            b + DVec3::new(dx, 1.95 - (i % 3) as f64 * 0.12, dz),
            Quat::from_rotation_y(if dz.abs() > 0.9 {
                0.0
            } else {
                std::f32::consts::FRAC_PI_2
            }) * Quat::from_rotation_z((0.1 * (k - 3.0)) as f32),
            Vec3::new(0.3, 0.5, 0.16),
            Shape::Sphere {
                radius: 1.0,
                segments: 14,
            },
            sa_leaf(i + 1),
        );
    }
    necro_part(
        world,
        "The bower bench",
        b + DVec3::new(0.0, 0.46, -0.45),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cuboid {
            size: [1.4, 0.07, 0.36],
        },
        wood,
    );
    for (i, dx) in [-0.6f64, 0.6].into_iter().enumerate() {
        necro_part(
            world,
            &format!("The bower bench leg {}", i + 1),
            b + DVec3::new(dx, 0.22, -0.45),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::Cuboid {
                size: [0.07, 0.44, 0.3],
            },
            wood,
        );
    }
}

/// The ale's day (SHOT-ONLY): the trestle with jugs and cups and the barrels behind it, the
/// garland pole with its ribbons and garlands, the butts with their target, the wrestling ring
/// of stakes and rope.
fn sa_props_day(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "The ale's trestle").is_some() {
        return;
    }
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let soil = StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world();
    let grass = StandardMaterial::preset(MaterialPreset::Grass).with_triplanar_world();
    let oak = StandardMaterial::hex(0x7a5634).with_roughness(0.75);
    let hoop = StandardMaterial::hex(0x3a3430)
        .with_metallic(0.6)
        .with_roughness(0.5);
    let clay = StandardMaterial::hex(0x9a5f3c).with_roughness(0.6);
    let peeled = StandardMaterial::hex(0xd8c8a4).with_roughness(0.7);
    let rope = StandardMaterial::hex(0xb09a6a).with_roughness(0.95);
    let one = Vec3::ONE;
    let cube = |x: f64, y: f64, z: f64| Shape::Cuboid {
        size: [x as f32, y as f32, z as f32],
    };
    let t = SA_TRESTLE;
    necro_part(
        world,
        "The ale's trestle",
        t + DVec3::Y * 0.78,
        Quat::IDENTITY,
        one,
        cube(2.4, 0.06, 0.78),
        wood,
    );
    for (i, dx) in [-0.95f64, 0.95].into_iter().enumerate() {
        for (j, lean) in [-0.28f32, 0.28].into_iter().enumerate() {
            necro_part(
                world,
                &format!("The ale's trestle leg {}{}", i + 1, j + 1),
                t + DVec3::new(dx, 0.38, lean as f64 * 0.55),
                Quat::from_rotation_x(lean),
                one,
                cube(0.07, 0.8, 0.07),
                wood,
            );
        }
    }
    // The barrels on their sides behind the trestle, one standing with its tap.
    for (i, (dx, standing)) in [(-0.9f64, false), (0.75, true)].into_iter().enumerate() {
        let at = t + DVec3::new(dx, 0.0, -1.15);
        let (rot, centre) = if standing {
            (Quat::IDENTITY, at + DVec3::Y * 0.42)
        } else {
            (
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                at + DVec3::Y * 0.33,
            )
        };
        necro_part(
            world,
            &format!("The ale's barrel {}", i + 1),
            centre,
            rot,
            Vec3::new(1.0, 1.0, 1.0),
            Shape::Cylinder {
                radius: 0.33,
                height: 0.84,
                segments: 0,
            },
            oak,
        );
        for (k, off) in [-0.3f32, 0.3].into_iter().enumerate() {
            let along = if standing {
                DVec3::Y * off as f64
            } else {
                DVec3::Z * off as f64
            };
            necro_part(
                world,
                &format!("The ale's barrel {} hoop {}", i + 1, k + 1),
                centre + along,
                rot,
                one,
                Shape::Cylinder {
                    radius: 0.342,
                    height: 0.05,
                    segments: 0,
                },
                hoop,
            );
        }
    }
    // Jugs and cups on the trestle.
    for (i, (dx, dz, big)) in [
        (-0.85, 0.1, true),
        (-0.55, -0.12, false),
        (-0.2, 0.15, false),
        (0.3, -0.05, true),
        (0.62, 0.18, false),
        (0.9, -0.15, false),
    ]
    .into_iter()
    .enumerate()
    {
        let (r, h) = if big { (0.085, 0.24) } else { (0.045, 0.1) };
        necro_part(
            world,
            &format!("The ale's jug {}", i + 1),
            t + DVec3::new(dx, 0.81 + h * 0.5, dz),
            Quat::IDENTITY,
            one,
            Shape::Cylinder {
                radius: r as f32,
                height: h as f32,
                segments: 0,
            },
            clay,
        );
    }
    // The garland pole: peeled ash, two garlands, ribbons down to pegs, leaves at the top.
    let p = SA_POLE;
    sa_rod(
        world,
        "The garland pole",
        p,
        p + DVec3::Y * 4.6,
        0.075,
        peeled,
    );
    necro_part(
        world,
        "The pole's leaves",
        p + DVec3::Y * 4.68,
        Quat::IDENTITY,
        Vec3::new(0.34, 0.42, 0.34),
        Shape::Sphere {
            radius: 1.0,
            segments: 16,
        },
        sa_leaf(1),
    );
    for (i, (y, r)) in [(4.05f64, 0.42f32), (3.2, 0.6)].into_iter().enumerate() {
        necro_part(
            world,
            &format!("The pole's garland {}", i + 1),
            p + DVec3::Y * y,
            Quat::IDENTITY,
            one,
            Shape::Torus {
                radius: r,
                tube: 0.075,
                segments: 32,
            },
            sa_leaf(i),
        );
        // Flowers in the garland.
        for k in 0..8 {
            let a = k as f64 * std::f64::consts::TAU / 8.0 + i as f64 * 0.3;
            let col = [0xd8c040, 0xe8e0d0, 0xc03838, 0xd8c040][k % 4];
            necro_part(
                world,
                &format!("The pole's garland {} flower {}", i + 1, k + 1),
                p + DVec3::new(a.cos() * r as f64, y + 0.05, a.sin() * r as f64),
                Quat::IDENTITY,
                one,
                Shape::Sphere {
                    radius: 0.055,
                    segments: 10,
                },
                StandardMaterial::hex(col).with_roughness(0.6),
            );
        }
    }
    for (i, col) in [
        0xb03030u32,
        0xd8b030,
        0xe8e0d0,
        0x3050a0,
        0x40803a,
        0xb03030,
    ]
    .into_iter()
    .enumerate()
    {
        let a = i as f64 * std::f64::consts::TAU / 6.0 + 0.25;
        let top = p + DVec3::new(a.cos() * 0.08, 4.35, a.sin() * 0.08);
        let foot = p + DVec3::new(a.cos() * 1.75, 0.05, a.sin() * 1.75);
        sa_rod(
            world,
            &format!("The pole's ribbon {}", i + 1),
            top,
            foot,
            0.018,
            StandardMaterial::hex(col).with_roughness(0.55),
        );
        necro_part(
            world,
            &format!("The pole's ribbon peg {}", i + 1),
            foot + DVec3::Y * 0.06,
            Quat::IDENTITY,
            one,
            cube(0.05, 0.14, 0.05),
            wood,
        );
    }
    // The butts: an earth bank turfed over, the straw target on its face toward the mark.
    let u = SA_BUTTS;
    let face = (SA_MARK - u).normalize();
    let yaw = f64::atan2(face.x, face.z) as f32;
    necro_part(
        world,
        "The butts bank",
        u + DVec3::Y * 0.6,
        Quat::from_rotation_y(yaw),
        one,
        cube(2.6, 1.2, 0.9),
        soil,
    );
    necro_part(
        world,
        "The butts turf",
        u + DVec3::Y * 1.22,
        Quat::from_rotation_y(yaw),
        one,
        cube(2.7, 0.06, 1.0),
        grass,
    );
    let target = u + face * 0.47 + DVec3::Y * 0.78;
    for (i, (r, col)) in [
        (0.46f32, 0xd8c890u32),
        (0.34, 0x262220),
        (0.22, 0xe8e0d0),
        (0.09, 0xb03030),
    ]
    .into_iter()
    .enumerate()
    {
        necro_part(
            world,
            &format!("The butts target {}", i + 1),
            target + face * (i as f64 * 0.012),
            Quat::from_rotation_arc(Vec3::Y, face.as_vec3()),
            one,
            Shape::Cylinder {
                radius: r,
                height: 0.06,
                segments: 0,
            },
            StandardMaterial::hex(col).with_roughness(0.9),
        );
    }
    // The ring: eight stakes and a rope round, the turf scuffed inside.
    let c = SA_RING;
    necro_part(
        world,
        "The ring's scuffed turf",
        c + DVec3::Y * 0.025,
        Quat::IDENTITY,
        one,
        Shape::Cylinder {
            radius: (SA_RING_R - 0.15) as f32,
            height: 0.01,
            segments: 0,
        },
        soil,
    );
    let stake = |k: usize| {
        let a = k as f64 * std::f64::consts::TAU / 8.0;
        c + DVec3::new(a.cos() * SA_RING_R, 0.0, a.sin() * SA_RING_R)
    };
    for k in 0..8 {
        sa_rod(
            world,
            &format!("The ring stake {}", k + 1),
            stake(k),
            stake(k) + DVec3::Y * 0.8,
            0.04,
            wood,
        );
        sa_rod(
            world,
            &format!("The ring rope {}", k + 1),
            stake(k) + DVec3::Y * 0.62,
            stake((k + 1) % 8) + DVec3::Y * 0.62,
            0.016,
            rope,
        );
    }
}

/// The King's garland of leaves and flowers on the player's head (SHOT-ONLY).
fn sa_crown(world: &mut World) -> bool {
    if case_before(world) || named_entity(world, "The King's garland").is_some() {
        return true;
    }
    let Some(me) = engine_script::quest_world::player(world) else {
        return true;
    };
    let ring = world
        .spawn((
            Name::new("The King's garland"),
            Transform::from_xyz(0.0, 0.47, 0.0),
            MeshRenderer::new(
                Shape::Torus {
                    radius: 0.245,
                    tube: 0.055,
                    segments: 28,
                },
                sa_leaf(1),
            ),
            ChildOf(me),
        ))
        .id();
    for k in 0..6 {
        let a = k as f64 * std::f64::consts::TAU / 6.0;
        let col = [0xd8c040u32, 0xe8e0d0, 0xc03838][k % 3];
        world.spawn((
            Name::new(format!("The King's garland flower {}", k + 1)),
            Transform::from_xyz(a.cos() * 0.245, 0.05, a.sin() * 0.245),
            MeshRenderer::new(
                Shape::Sphere {
                    radius: 0.045,
                    segments: 10,
                },
                StandardMaterial::hex(col).with_roughness(0.6),
            ),
            ChildOf(ring),
        ));
    }
    true
}

/// Three arrows in the target, two in the white and one on the pin (SHOT-ONLY).
fn sa_arrows(world: &mut World) -> bool {
    if case_before(world) || named_entity(world, "Arrow 1").is_some() {
        return true;
    }
    let u = SA_BUTTS;
    let face = (SA_MARK - u).normalize();
    let side = DVec3::new(face.z, 0.0, -face.x);
    let target = u + face * 0.5 + DVec3::Y * 0.78;
    for (i, (s, y, tilt)) in [
        (0.02f64, 0.01f64, 0.05f64),
        (-0.17, 0.12, -0.08),
        (0.15, -0.14, 0.1),
    ]
    .into_iter()
    .enumerate()
    {
        let tip = target + side * s + DVec3::Y * y;
        let back = tip + (face + side * tilt + DVec3::Y * 0.06).normalize() * 0.62;
        sa_rod(
            world,
            &format!("Arrow {}", i + 1),
            tip,
            back,
            0.007,
            StandardMaterial::hex(0xb89a6a).with_roughness(0.7),
        );
        necro_part(
            world,
            &format!("Arrow {} fletching", i + 1),
            back - (back - tip).normalize() * 0.06,
            Quat::from_rotation_arc(Vec3::Y, (back - tip).normalize().as_vec3()),
            Vec3::ONE,
            Shape::Cuboid {
                size: [0.06, 0.11, 0.005],
            },
            StandardMaterial::hex(0xe8e0d0).with_roughness(0.8),
        );
    }
    true
}

/// The bladder ball by the trestle at `at` (SHOT-ONLY), or gone down the lane.
fn sa_ball(world: &mut World, at: Option<DVec3>) -> bool {
    arms_despawn(world, "The bladder ball");
    if let Some(at) = at.filter(|_| !case_before(world)) {
        necro_part(
            world,
            "The bladder ball",
            at,
            Quat::IDENTITY,
            Vec3::new(1.0, 0.9, 1.0),
            Shape::Sphere {
                radius: 0.14,
                segments: 16,
            },
            StandardMaterial::hex(0xd8c8a0).with_roughness(0.5),
        );
    }
    true
}

/// The takings counted out on the trestle in the evening (SHOT-ONLY): three piles of pence by
/// the King's box.
fn sa_coins(world: &mut World) {
    if case_before(world) || named_entity(world, "The takings 1").is_some() {
        return;
    }
    let brass = StandardMaterial::hex(0xb08a3a)
        .with_metallic(0.8)
        .with_roughness(0.35);
    let t = SA_TRESTLE + DVec3::Y * 0.81;
    let mut n = 0;
    for (px, pz, h) in [(-0.35f64, 0.05f64, 9), (-0.12, -0.08, 7), (0.08, 0.1, 11)] {
        for k in 0..h {
            n += 1;
            necro_part(
                world,
                &format!("The takings {n}"),
                t + DVec3::new(px + (k % 2) as f64 * 0.004, k as f64 * 0.0065, pz),
                Quat::IDENTITY,
                Vec3::ONE,
                Shape::Cylinder {
                    radius: 0.022,
                    height: 0.006,
                    segments: 0,
                },
                brass,
            );
        }
    }
    necro_part(
        world,
        "The King's box",
        t + DVec3::new(0.42, 0.09, -0.05),
        Quat::from_rotation_y(0.3),
        Vec3::ONE,
        Shape::Cuboid {
            size: [0.3, 0.18, 0.2],
        },
        StandardMaterial::hex(0x6a4a2a).with_roughness(0.7),
    );
}

fn sa_api(world: &mut World, args: Value) {
    let _ = call_api(world, "story.shrine_ale", args);
}

fn sa_quiet(world: &mut World, quiet: bool) {
    sa_api(world, json!({"act": "quiet", "quiet": quiet}));
}

fn sa_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        SA_YARN
    }
}

/// The shots' talk with `who`, the player put at `me` before them.
fn sa_talk(world: &mut World, who: &str, me: DVec3) -> bool {
    let Some(at) = bones_at(world, who) else {
        return false;
    };
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    fence_put_player(world, me, at);
    let file = sa_file(world);
    fence_talk(world, who, file);
    world.resource_mut::<OfficesShot>().with = who.into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The Valley on the green (SHOT-ONLY: their walks skipped), the wardens behind the trestle,
/// everyone's errands off; `only` some of the crowd (all when empty). Before this round
/// nobody is out on the green.
fn sa_crowd(world: &mut World, only: &[&str]) -> bool {
    if case_before(world) {
        necro_park(world, &[]);
        return true;
    }
    let mut keep: Vec<&str> = vec!["Mother Agnet", "Orm Saddler"];
    stranger_put(world, "Mother Agnet", SA_AGNET, SA_AT_TRESTLE);
    stranger_put(
        world,
        "Orm Saddler",
        SA_ORM,
        SA_AT_TRESTLE + DVec3::new(1.0, 0.0, 0.0),
    );
    for (who, at, face) in SA_CROWD {
        if only.is_empty() || only.contains(&who) {
            stranger_put(world, who, at, face);
            keep.push(who);
        }
    }
    offices_keep(world, &keep);
    true
}

/// Whether a bark with `needle` anywhere in it is in the air.
pub(super) fn sa_barked(world: &mut World, needle: &str) -> bool {
    call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["barks"].as_array().cloned())
        .is_some_and(|b| {
            b.iter()
                .any(|x| x["text"].as_str().is_some_and(|t| t.contains(needle)))
        })
}

/// The sky at `hour` of a day at the end of May, when parishes held their Whitsun ales (light
/// till past eight).
fn sa_sky(world: &mut World, hour: f64) {
    // An English latitude (the records are English): at the yard's default 35 degrees the sun
    // sets at seven in late May, and the count would be filmed in the dark.
    let climate = world
        .resource::<TypeRegistry>()
        .resource("Climate")
        .map(|r| r.patch);
    if let Some(patch) = climate {
        let _ = patch(world, json!({"latitude_deg": 52.0}));
    }
    let sky = world
        .resource::<TypeRegistry>()
        .resource("Sky")
        .map(|r| r.patch);
    if let Some(patch) = sky {
        let _ = patch(
            world,
            json!({"hour": hour, "day_of_year": 146.0, "hours_per_second": 0.0}),
        );
    }
}

/// A jump (once per moment) to `hour` of `day`: the story stopped and hushed, the ale's steps
/// held till the folk are put, the sky at the hour.
fn sa_jump(world: &mut World, day: u64, hour: f64) {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    sa_quiet(world, true);
    purge_pass_until(world, day as f64 * 24.0 + hour);
    sa_sky(world, hour);
    stranger_settle(world);
}

/// Corin Wainer and Imke Dunmore gone to sit under the bower (out of the games' shots).
fn sa_bower_folk(world: &mut World) {
    stranger_put(
        world,
        "Corin Wainer",
        DVec3::new(16.95, 0.0, 12.05),
        SA_POLE,
    );
    stranger_put(
        world,
        "Imke Dunmore",
        DVec3::new(16.35, 0.0, 12.95),
        SA_POLE,
    );
    offices_keep(world, &["Corin Wainer", "Imke Dunmore"]);
}

/// Two days before the ale (once): Mother Agnet by the shrine, the player before her.
fn sa_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        necro_park(world, &["Mother Agnet"]);
        stranger_put(world, "Mother Agnet", SA_AGNET_SHRINE, SA_AT_SHRINE);
        offices_keep(world, &["Mother Agnet"]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_talk(world, "Mother Agnet", SA_AT_SHRINE)
}

/// By the shrine: its stone and its torn thatch, Mother Agnet beside it, the player.
fn sa_shrine_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(12.6, 2.05, 13.4), DVec3::new(8.9, 1.0, 17.5))
}

fn sa_to_garr(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        necro_park(world, &["Garr Holm"]);
        stranger_put(world, "Garr Holm", WOUNDS_GARR, WOUNDS_AT_ANVIL);
        offices_keep(world, &["Garr Holm"]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_talk(world, "Garr Holm", WOUNDS_AT_ANVIL)
}

fn sa_to_gerda(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        necro_park(world, &["Gerda Lowe"]);
        stranger_put(world, "Gerda Lowe", OFFICES_GERDA, OFFICES_BY_GERDA);
        offices_keep(world, &["Gerda Lowe"]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_talk(world, "Gerda Lowe", OFFICES_BY_GERDA)
}

/// The eve of the ale (once): the other houses asked (SHOT-ONLY: off-shot), the boughs cut
/// at the woodline (SHOT-ONLY: the act for the walk there); Mother Agnet on the empty green.
fn sa_boughs_eve(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        for who in ["Wenna Kell", "Corin Wainer", "Harl Brand", "Imke Dunmore"] {
            sa_api(world, json!({"act": "ask", "who": who}));
        }
        sa_api(world, json!({"act": "cut"}));
        sa_jump(world, SA_DAY - 1, 16.5);
        necro_park(world, &["Mother Agnet"]);
        stranger_put(world, "Mother Agnet", SA_AGNET_BOUGHS, SA_AT_BOUGHS);
        offices_keep(world, &["Mother Agnet"]);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_quiet(world, false);
    sa_talk(world, "Mother Agnet", SA_AT_BOUGHS)
}

/// The bower goes up once the boughs are brought (SHOT-ONLY: its building skipped).
fn sa_bower_up(world: &mut World) -> bool {
    let up = call_api(world, "story.shrine_ale", json!({}))
        .map(|s| s["bower"] == true)
        .unwrap_or(false);
    if up {
        sa_bower(world);
    }
    true
}

/// From the south-west of the two: Mother Agnet before the bower's place, the player.
fn sa_boughs_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(12.0, 2.1, 17.8), DVec3::new(15.0, 1.1, 13.4))
}

/// Rest day, eleven (once): the ale's things out on the green, the Valley come to it.
fn sa_ale_day(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sa_jump(world, SA_DAY, 11.02);
        if !case_before(world) {
            sa_props_day(world);
        }
        necro_park(world, &[]);
        fence_put_player(world, DVec3::new(9.1, 0.6, 10.2), SA_POLE);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_crowd(world, &[]);
    sa_quiet(world, false);
    case_show(world, None)
}

/// The green from the north-west over the trestle: the barrels, the bower, the garland pole,
/// the ring, the butts in the far corner, the shrine.
fn sa_green_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(6.4, 3.5, 7.2), DVec3::new(13.6, 0.7, 15.4))
}

/// The folk clear of the camera's line to the trestle (the ones by it gone to the games).
const SA_AWAY_FROM_TRESTLE: [&str; 9] = [
    "Corin Wainer",
    "Imke Dunmore",
    "Gerda Lowe",
    "Kit Fenn",
    "Pell Wainer",
    "Edric Holm",
    "Tam Kell",
    "Ostrow",
    "Brannoc Tull",
];

fn sa_to_trestle(world: &mut World) -> bool {
    necro_park(world, &[]);
    sa_crowd(world, &SA_AWAY_FROM_TRESTLE);
    sa_talk(world, "Mother Agnet", SA_AT_TRESTLE)
}

/// At the trestle from the green: the jugs, the barrels behind, the wardens.
fn sa_trestle_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(13.3, 1.9, 13.75), DVec3::new(11.05, 0.9, 11.25))
}

/// Noon (once): the player under the bower; the young are to name the King.
fn sa_noon(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sa_jump(world, SA_DAY, 12.02);
        fence_put_player(world, SA_KING_AT, SA_TRESTLE + DVec3::Y * 0.6);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_noon_put(world);
    sa_quiet(world, false);
    case_show(world, None)
}

/// Mother Agnet come over to the bower to cry the King (SHOT-ONLY), the player under it.
const SA_AGNET_KING: DVec3 = DVec3::new(14.75, 0.0, 13.35);

fn sa_noon_put(world: &mut World) -> bool {
    sa_crowd(world, &[]);
    if !case_before(world) {
        stranger_put(world, "Mother Agnet", SA_AGNET_KING, SA_KING_AT);
        stranger_put(
            world,
            "Imke Dunmore",
            DVec3::new(13.9, 0.0, 14.35),
            SA_KING_AT,
        );
        stranger_put(
            world,
            "Corin Wainer",
            DVec3::new(13.35, 0.0, 13.3),
            SA_KING_AT,
        );
        offices_keep(world, &["Mother Agnet", "Imke Dunmore", "Corin Wainer"]);
        fence_put_player(world, SA_KING_AT, SA_AGNET_KING + DVec3::Y * 0.6);
    }
    true
}

/// The King under the bower from the green's south side (clear of the pole's ribbons),
/// crowned with leaves, Mother Agnet crying it.
fn sa_king_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(16.75, 1.8, 16.4), DVec3::new(15.35, 1.05, 12.7))
}

/// Pim Hale at their door "at Halfbell" (the yard's lane door, SHOT-ONLY).
fn sa_to_pim(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        stranger_put(world, "Pim Hale", REV_AMA, REV_AT_DOOR);
        offices_keep(world, &["Pim Hale"]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_talk(world, "Pim Hale", REV_AT_DOOR)
}

/// The rest of Halfbell gives (SHOT-ONLY: off-shot); back to the warden with the box.
fn sa_to_hand(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let _ = call_api(world, "story.stop", json!({}));
        offices_hush(world);
        for who in ["Corran Pike", "Maddy Croft"] {
            sa_api(world, json!({"act": "box", "who": who}));
        }
        stranger_put(world, "Pim Hale", DVec3::new(170.0, 0.0, 90.0), SA_POLE);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_to_trestle(world)
}

/// Two o'clock (once): Tam Kell at the mark, the player beside them.
fn sa_butts_time(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sa_jump(world, SA_DAY, 14.02);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_butts_put(world);
    sa_quiet(world, false);
    case_show(world, None)
}

const SA_TAM_MARK: DVec3 = DVec3::new(15.95, 0.0, 15.55);
const SA_AT_MARK: DVec3 = DVec3::new(14.75, 0.6, 16.55);

fn sa_butts_put(world: &mut World) -> bool {
    sa_crowd(world, &[]);
    if !case_before(world) {
        sa_bower_folk(world);
        stranger_put(world, "Tam Kell", SA_TAM_MARK, SA_BUTTS);
        offices_keep(world, &["Tam Kell"]);
        fence_put_player(world, SA_AT_MARK, SA_BUTTS + DVec3::Y * 0.8);
    }
    true
}

/// Behind the mark toward the butts: Tam Kell and the player, the target on its bank.
fn sa_butts_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(12.6, 2.35, 13.5), DVec3::new(17.6, 0.8, 18.4))
}

fn sa_to_tam(world: &mut World) -> bool {
    sa_butts_put(world);
    sa_talk(world, "Tam Kell", SA_AT_MARK)
}

/// The target close: the arrows in it, the mark behind.
fn sa_target_view(_: &mut World) -> (DVec3, DVec3) {
    let u = SA_BUTTS;
    let face = (SA_MARK - u).normalize();
    let side = DVec3::new(face.z, 0.0, -face.x);
    (
        u + face * 3.3 + side * 1.3 + DVec3::Y * 1.45,
        u + face * 0.45 + DVec3::Y * 0.8,
    )
}

/// Three o'clock (once): Brannoc Tull in the ring, Ostrow at the rope crying it.
fn sa_ring_time(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sa_jump(world, SA_DAY, 15.02);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_ring_put(world);
    sa_quiet(world, false);
    case_show(world, None)
}

fn sa_ring_put(world: &mut World) -> bool {
    sa_crowd(world, &[]);
    if !case_before(world) {
        let c = SA_RING;
        stranger_put(
            world,
            "Brannoc Tull",
            c + DVec3::new(0.35, 0.0, 0.3),
            c + DVec3::X * 3.0,
        );
        stranger_put(world, "Ostrow", c + DVec3::new(1.5, 0.0, -1.55), SA_GREEN);
        offices_keep(world, &["Brannoc Tull", "Ostrow"]);
        fence_put_player(world, c + DVec3::new(2.9, 0.6, 0.9), c + DVec3::Y * 0.6);
    }
    true
}

/// From the green toward the ring: Brannoc Tull inside the rope, Ostrow at it, the player.
fn sa_ring_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(13.6, 2.4, 12.9), DVec3::new(9.5, 0.6, 14.6))
}

/// Four o'clock (once): the ring done (SHOT-ONLY: thrown off-shot); the young kick a bladder
/// by the trestle.
fn sa_football_time(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sa_api(world, json!({"act": "game", "game": "ring", "won": false}));
        sa_jump(world, SA_DAY, 16.02);
        sa_ball(world, Some(SA_BALL));
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_young_put(world);
    sa_quiet(world, false);
    case_show(world, None)
}

const SA_YOUNG: [(&str, DVec3); 3] = [
    ("Kit Fenn", DVec3::new(12.25, 0.0, 12.95)),
    ("Pell Wainer", DVec3::new(13.55, 0.0, 12.75)),
    ("Edric Holm", DVec3::new(13.1, 0.0, 13.75)),
];
const SA_AT_KIT: DVec3 = DVec3::new(12.0, 0.6, 14.3);

/// The folk clear of the young's game: the wardens behind the trestle, the rest at the ring,
/// the butts and the far side.
const SA_CLEAR_OF_BALL: [&str; 5] = [
    "Garr Holm",
    "Gerda Lowe",
    "Tam Kell",
    "Ostrow",
    "Brannoc Tull",
];

fn sa_young_put(world: &mut World) -> bool {
    necro_park(world, &[]);
    sa_crowd(world, &SA_CLEAR_OF_BALL);
    if !case_before(world) {
        sa_bower_folk(world);
        for (who, at) in SA_YOUNG {
            stranger_put(world, who, at, SA_BALL);
        }
        offices_keep(world, &["Kit Fenn", "Pell Wainer", "Edric Holm"]);
        fence_put_player(world, DVec3::new(15.0, 0.6, 12.4), SA_BALL);
    }
    true
}

/// From the green toward the trestle: the young about the ball, the jugs and barrels behind.
fn sa_football_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(16.2, 2.8, 15.4), DVec3::new(12.2, 0.4, 12.2))
}

fn sa_to_kit(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sa_ball(world, Some(SA_BALL_DOWN));
    }
    sa_young_put(world);
    sa_talk(world, "Kit Fenn", SA_AT_KIT)
}

/// The young down the lane (SHOT-ONLY: their walk skipped) and the ball with them.
fn sa_young_gone(world: &mut World) -> bool {
    for (i, (who, _)) in SA_YOUNG.iter().enumerate() {
        stranger_put(
            world,
            who,
            DVec3::new(172.0 + 2.0 * i as f64, 0.0, 92.0),
            SA_POLE,
        );
    }
    sa_ball(world, None)
}

/// Seven (once): the ale done, the takings on the trestle; the wardens count.
fn sa_count_time(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sa_jump(world, SA_DAY, 19.02);
        sa_coins(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    sa_count_put(world);
    sa_quiet(world, false);
    case_show(world, Some("shrine_ale"))
}

fn sa_count_put(world: &mut World) -> bool {
    sa_crowd(
        world,
        &[
            "Garr Holm",
            "Wenna Kell",
            "Harl Brand",
            "Corin Wainer",
            "Imke Dunmore",
            "Tam Kell",
        ],
    );
    if !case_before(world) {
        stranger_put(world, "Tam Kell", DVec3::new(13.4, 0.0, 12.9), SA_TRESTLE);
        offices_keep(world, &["Tam Kell"]);
        fence_put_player(
            world,
            SA_AT_TRESTLE + DVec3::new(0.55, 0.0, 0.15),
            SA_TRESTLE + DVec3::Y * 0.8,
        );
    }
    true
}

/// The trestle in the evening: the pence counted out in piles, the wardens, the Valley.
fn sa_count_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(12.9, 2.1, 14.5), DVec3::new(11.2, 0.85, 11.1))
}

/// The round's shots (`shrine_ale`), and the same places before it (`shrine_ale_before`).
pub fn sa_shots(dir: String, before: bool) -> ShotScript {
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
            sa_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            sa_props_base(world);
        }
    };
    let go = move |world: &mut World, _: &mut Editor| {
        let hour = 9.6;
        let day = SA_DAY - 2;
        sa_sky(world, hour);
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
        // Received a year ago into Imke Dunmore's household (SHOT-ONLY: R59's reception as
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
            "story.offices",
            "story.arms",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        // The dead and the barrow keep to their own rounds' shots.
        for q in ["story.revenant", "story.necromancer"] {
            let _ = call_api(world, q, json!({"act": "begin", "day": day as i64 + 60}));
        }
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        sa_api(
            world,
            json!({"act": "at", "green": at(SA_GREEN), "butts": at(SA_MARK),
                   "ring": at(SA_RING)}),
        );
        fence_put_player(world, SA_AT_SHRINE, SA_SHRINE);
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
        sa_before_moments()
    } else {
        sa_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(12.6, 2.05, 13.4), DVec3::new(8.9, 1.0, 17.5)),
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

/// A moment's shape: its name ("" for a step without a picture), when, and its camera.
macro_rules! sa_moment {
    ($name:expr, $when:expr, $camera:expr) => {
        LiveMoment {
            name: $name,
            when: $when,
            camera: $camera,
            layout: story_layout,
        }
    };
}

/// The shrine ale shots' moments (round 71).
fn sa_moments() -> Vec<LiveMoment> {
    vec![
        // Two days before: Mother Agnet by the shrine.
        sa_moment!("", |w| law_clock(w) > 3.0 && sa_morning(w), sa_shrine_view),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "About the shrine ale", None))
                    || case_since(w) > 25.0
            },
            sa_shrine_view
        ),
        sa_moment!(
            "r71_00_the_shrines_roof",
            |w| stranger_said(w, "Whoever does the most for the ale", 20.0) && case_since(w) > 1.2,
            sa_shrine_view
        ),
        // Round the houses.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_to_garr(w),
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "For the shrine ale.", None))
                    || case_since(w) > 25.0
            },
            offices_talk_view
        ),
        sa_moment!(
            "r71_01_a_measure_of_malt",
            |w| stranger_said(w, "For the roof? Take a measure of malt", 16.0)
                && case_since(w) > 1.2,
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_to_gerda(w),
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "For the shrine ale.", None))
                    || case_since(w) > 25.0
            },
            offices_talk_view
        ),
        sa_moment!(
            "r71_02_not_a_penny",
            |w| stranger_said(w, "The shrine's roof never kept", 16.0) && case_since(w) > 1.2,
            offices_talk_view
        ),
        // The boughs on the eve; the bower goes up.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_boughs_eve(w),
            sa_boughs_view
        ),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "The boughs for the bower.", None))
                    || case_since(w) > 25.0
            },
            sa_boughs_view
        ),
        sa_moment!(
            "",
            |w| {
                stranger_said(w, "Somebody will sit under it", 16.0)
                    && sa_bower_up(w)
                    && case_show(w, Some("shrine_ale"))
            },
            sa_boughs_view
        ),
        sa_moment!(
            "r71_03_the_boughs_for_the_bower",
            |w| case_since(w) > 1.2,
            sa_boughs_view
        ),
        // Rest day: the ale open on the green.
        sa_moment!("", |w| case_since(w) > 2.0 && sa_ale_day(w), sa_green_view),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "The shrine ale's open!") && sa_crowd(w, &[]) && case_mark(w))
                    || case_since(w) > 40.0
            },
            sa_green_view
        ),
        sa_moment!(
            "r71_04_the_shrine_ale_is_open",
            |w| case_since(w) > 1.0,
            sa_green_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_to_trestle(w),
            sa_trestle_view
        ),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "A quart of the shrine's ale.", None))
                    || case_since(w) > 25.0
            },
            sa_trestle_view
        ),
        sa_moment!(
            "r71_05_a_penny_for_the_roof",
            |w| stranger_said(w, "A penny for the roof.", 16.0) && case_since(w) > 1.2,
            sa_trestle_view
        ),
        // Noon: King of the ale.
        sa_moment!("", |w| case_since(w) > 2.0 && sa_noon(w), sa_king_view),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "King of the ale!") && sa_crown(w) && sa_noon_put(w) && case_mark(w))
                    || case_since(w) > 40.0
            },
            sa_king_view
        ),
        sa_moment!(
            "r71_06_king_of_the_ale",
            |w| case_since(w) > 1.0,
            sa_king_view
        ),
        // The King's box round Halfbell.
        sa_moment!(
            "",
            |w| case_since(w) > 2.5 && sa_to_pim(w),
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "For the shrine's box.", None))
                    || case_since(w) > 25.0
            },
            offices_talk_view
        ),
        sa_moment!(
            "r71_07_for_the_shrines_box",
            |w| stranger_said(w, "3 for the roof.", 16.0) && case_since(w) > 1.2,
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_to_hand(w),
            sa_trestle_view
        ),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "The King's box.", None))
                    || case_since(w) > 25.0
            },
            sa_trestle_view
        ),
        sa_moment!("r71_08_the_kings_box", |w| case_options(w), sa_trestle_view),
        sa_moment!(
            "",
            |w| case_choose(w, "All of it", None) || case_since(w) > 25.0,
            sa_trestle_view
        ),
        sa_moment!(
            "",
            |w| stranger_said(w, "Bless them. And you.", 16.0),
            sa_trestle_view
        ),
        // The butts at two.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_butts_time(w),
            sa_butts_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "To the butts!") && sa_butts_put(w) && case_mark(w))
                    || case_since(w) > 40.0
            },
            sa_butts_view
        ),
        sa_moment!(
            "r71_09_to_the_butts",
            |w| case_since(w) > 1.0,
            sa_butts_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_to_tam(w),
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "I'll shoot at the butts.", None))
                    || case_since(w) > 25.0
            },
            offices_talk_view
        ),
        sa_moment!(
            "r71_10_three_arrows",
            |w| case_options(w),
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "Three arrows.", Some(true)) || case_since(w) > 25.0,
            sa_target_view
        ),
        sa_moment!(
            "r71_11_two_in_the_white",
            |w| {
                stranger_said(w, "Two in the white", 16.0) && sa_arrows(w) && case_since(w) > 1.2
            },
            sa_target_view
        ),
        // The ring at three.
        sa_moment!("", |w| case_since(w) > 2.0 && sa_ring_time(w), sa_ring_view),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "The ring!") && sa_ring_put(w) && case_mark(w))
                    || case_since(w) > 40.0
            },
            sa_ring_view
        ),
        sa_moment!("r71_12_the_ring", |w| case_since(w) > 1.0, sa_ring_view),
        // Football at four.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_football_time(w),
            sa_football_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "Football!") && sa_young_put(w) && case_mark(w))
                    || case_since(w) > 40.0
            },
            sa_football_view
        ),
        sa_moment!("r71_13_football", |w| case_since(w) > 1.0, sa_football_view),
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_to_kit(w),
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "Not on the green.", None))
                    || case_since(w) > 25.0
            },
            offices_talk_view
        ),
        sa_moment!(
            "r71_14_not_on_the_green",
            |w| case_options(w),
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "Kick it once more", Some(true)) || case_since(w) > 25.0,
            offices_talk_view
        ),
        sa_moment!(
            "",
            |w| stranger_said(w, "All right! All right.", 16.0) && sa_young_gone(w),
            offices_talk_view
        ),
        // Seven: the count.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && sa_count_time(w),
            sa_count_view
        ),
        sa_moment!(
            "",
            |w| {
                ((sa_barked(w, "chits. The roof's paid for") || sa_barked(w, "chits. Half a roof"))
                    && sa_count_put(w)
                    && case_show(w, Some("shrine_ale")))
                    || case_since(w) > 40.0
            },
            sa_count_view
        ),
        sa_moment!(
            "r71_15_the_roof_paid_for",
            |w| case_since(w) > 1.0,
            sa_count_view
        ),
    ]
}

/// The same places and hours before this round.
fn sa_before_moments() -> Vec<LiveMoment> {
    vec![
        sa_moment!("", |w| law_clock(w) > 3.0 && sa_morning(w), sa_shrine_view),
        sa_moment!(
            "r71b_00_nothing_to_ask_for",
            |w| standing_greeted(w) && case_since(w) > 3.0,
            sa_shrine_view
        ),
        sa_moment!("", |w| case_since(w) > 1.0 && sa_ale_day(w), sa_green_view),
        sa_moment!(
            "r71b_01_rest_day_on_the_green",
            |w| case_since(w) > 10.0,
            sa_green_view
        ),
        sa_moment!("", |w| case_since(w) > 1.0 && sa_noon(w), sa_king_view),
        sa_moment!(
            "r71b_02_noon_nobody",
            |w| case_since(w) > 10.0,
            sa_king_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 1.0 && sa_football_time(w),
            sa_football_view
        ),
        sa_moment!(
            "r71b_03_four_oclock_quiet",
            |w| case_since(w) > 10.0,
            sa_football_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 1.0 && sa_count_time(w),
            sa_count_view
        ),
        sa_moment!(
            "r71b_04_the_shrine_still_leaks",
            |w| case_since(w) > 10.0,
            sa_count_view
        ),
    ]
}

// ------------------------------------------------------------------------------------------
// Round 72: beating the bounds (bounds.rs). On Rogation Monday the Valley walks its bounds
// behind its cross, banners and bells: the gospel read under the oak and the boys switched,
// the long field's stone found crept into Ostrow's barley and the newcomer bumped on it, a
// new hedge across the old way thrown down, and at the ford Halfbell's walk met on the meadow
// both claim; then bread and ale at the cross.

const BD_YARN: &str = "dialogue/shared/bounds.yarn";
const BD_DAY: u64 = 24;
/// The walk's stations (SHOT-ONLY: laid out on a meadow beyond the yard and sent with the act
/// "at"): the cross on the ale's green by the shrine, the oak east of it, the long field's
/// stone at the barley's head, the old way where the new hedge crosses it, the ford meadow.
const BD_CROSS: DVec3 = DVec3::new(11.8, 0.0, 14.7);
const BD_OAK: DVec3 = DVec3::new(32.0, 0.0, 13.6);
const BD_STONE: DVec3 = DVec3::new(40.4, 0.0, 29.5);
const BD_HEDGE: DVec3 = DVec3::new(24.0, 0.0, 36.2);
const BD_FORD: DVec3 = DVec3::new(23.4, 0.0, 47.2);
/// The oak's trunk; the thorn on the balk the stone stood by, where it stood, and where it
/// stands now (nine feet into Ostrow's barley).
const BD_OAK_TREE: DVec3 = DVec3::new(33.8, 0.0, 11.0);
const BD_THORN: DVec3 = DVec3::new(37.95, 0.0, 31.05);
const BD_STONE_TRUE: DVec3 = DVec3::new(38.55, 0.0, 31.15);
const BD_STONE_CREPT: DVec3 = DVec3::new(41.29, 0.0, 31.15);
/// The headland track along the barley's head, the strips (Brisks', Ostrow's, another's)
/// and where their ridges begin.
const BD_HEADLAND_Z: f64 = 29.4;
pub(super) const BD_STRIPS: [(f64, f64); 3] = [(32.4, 37.6), (38.9, 44.0), (44.4, 49.6)];
const BD_STRIP_Z: (f64, f64) = (30.6, 47.0);
const BD_RIDGE_Z0: f64 = 31.8;
/// The old way south to the ford, the new hedge across it, the stream (east to west).
const BD_WAY_X: f64 = 24.0;
const BD_HEDGE_Z: f64 = 38.6;
const BD_HEDGE_X: (f64, f64) = (19.4, 30.6);
const BD_STREAM_Z: f64 = 53.6;
const BD_STREAM_HALF: f64 = 2.1;
/// The stone on the ford meadow the two walks set a foot on.
const BD_FORD_STONE: DVec3 = DVec3::new(23.5, 0.0, 48.75);
/// The bread and ale on a cloth by the shrine, after.
const BD_CLOTH: DVec3 = DVec3::new(11.0, 0.0, 16.6);

/// The folk the yard lacks for the walk (talkers with stand-in bodies), parked off-shot.
const BD_FOLK: [(&str, &str, u32); 5] = [
    ("Fenwick Marsh", "field_hand", 0x9a9488),
    ("Aldous Penn", "reeve", 0x4a3a2a),
    ("Garr Holm", "smith", 0x5a4a40),
    ("Corin Wainer", "carpenter", 0x6a5a3a),
    ("Merrit Penn", "shepherd", 0x6a6a4a),
];

pub(super) fn bd_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in BD_FOLK.iter().enumerate() {
        if named_entity(world, name).is_some() {
            continue;
        }
        let feet = DVec3::new(170.0 + 2.0 * i as f64, 0.0, 96.0);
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

/// A flat piece of ground (SHOT-ONLY) from `x0`..`x1` by `z0`..`z1`, at `y`.
pub(super) fn bd_ground(
    world: &mut World,
    name: &str,
    x: (f64, f64),
    z: (f64, f64),
    y: f64,
    m: StandardMaterial,
) {
    necro_part(
        world,
        name,
        DVec3::new((x.0 + x.1) * 0.5, y, (z.0 + z.1) * 0.5),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Plane {
            size: [(x.1 - x.0) as f32, (z.1 - z.0) as f32],
            subdivisions: 1,
        },
        m,
    );
}

/// A tree (SHOT-ONLY) `h` meters high: a trunk and a crown of leafy balls, turned by its
/// name; `water` a willow or alder by the stream (paler, drooping).
pub(super) fn bd_tree(world: &mut World, name: &str, at: DVec3, h: f64, water: bool) {
    use engine::render::MaterialPreset;
    let bark = StandardMaterial::preset(MaterialPreset::Bark).with_triplanar_world();
    let trunk_h = h * 0.55;
    let r = (h * 0.032).max(0.1);
    necro_part(
        world,
        &format!("{name} trunk"),
        at + DVec3::Y * (trunk_h * 0.5),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cylinder {
            radius: r as f32,
            height: trunk_h as f32,
            segments: 0,
        },
        bark,
    );
    let crown = h * 0.3;
    let c = at + DVec3::Y * (h - crown * 0.95);
    let balls: [(f64, f64, f64, f64); 6] = [
        (0.0, 0.2, 0.0, 0.85),
        (0.6, -0.1, 0.25, 0.68),
        (-0.55, -0.05, -0.3, 0.7),
        (0.15, -0.2, -0.62, 0.64),
        (-0.3, 0.05, 0.6, 0.62),
        (0.35, 0.4, -0.2, 0.55),
    ];
    let seed = name.bytes().map(|b| b as usize).sum::<usize>();
    let turn = seed as f64 * 0.37;
    let (s, co) = turn.sin_cos();
    let willow = [0x8a9a5c, 0x7e9254, 0x96a466];
    for (i, (dx, dy, dz, k)) in balls.iter().enumerate() {
        let (x, z) = (dx * co - dz * s, dx * s + dz * co);
        let m = if water {
            StandardMaterial::hex(willow[(i + seed) % 3]).with_roughness(0.85)
        } else {
            sa_leaf(i + seed)
        };
        let sy = if water { 1.3 } else { 0.92 };
        necro_part(
            world,
            &format!("{name} crown {i}"),
            c + DVec3::new(x * crown, dy * crown * sy, z * crown),
            Quat::IDENTITY,
            Vec3::new(1.0, sy as f32, 1.0),
            Shape::Sphere {
                radius: (k * crown) as f32,
                segments: 0,
            },
            m,
        );
    }
}

/// The oak the gospel is read under (SHOT-ONLY): a thick trunk, four limbs and a broad crown.
fn bd_oak(world: &mut World) {
    use engine::render::MaterialPreset;
    let bark = StandardMaterial::preset(MaterialPreset::Bark).with_triplanar_world();
    let o = BD_OAK_TREE;
    necro_part(
        world,
        "Bd land oak trunk",
        o + DVec3::Y * 1.7,
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cylinder {
            radius: 0.5,
            height: 3.4,
            segments: 0,
        },
        bark,
    );
    for (i, (dx, dz)) in [(2.3, 1.1), (-2.1, 1.5), (1.4, -2.2), (-1.6, -1.8)]
        .into_iter()
        .enumerate()
    {
        sa_rod(
            world,
            &format!("Bd land oak limb {}", i + 1),
            o + DVec3::Y * 2.7,
            o + DVec3::new(dx, 4.7, dz),
            0.2,
            bark,
        );
    }
    let oaks = [0x3e5e26, 0x4a6a2c, 0x36561f, 0x52722f];
    let balls: [(f64, f64, f64, f64); 10] = [
        (0.0, 6.4, 0.0, 2.2),
        (2.4, 5.4, 1.0, 1.8),
        (-2.3, 5.5, 1.4, 1.8),
        (1.5, 5.6, -2.3, 1.7),
        (-1.7, 5.3, -2.0, 1.7),
        (0.4, 5.0, 2.5, 1.6),
        (3.0, 4.9, -0.8, 1.4),
        (-3.0, 4.8, -0.2, 1.4),
        (0.9, 7.0, 1.1, 1.5),
        (-0.8, 6.9, -1.0, 1.5),
    ];
    for (i, (dx, dy, dz, r)) in balls.into_iter().enumerate() {
        necro_part(
            world,
            &format!("Bd land oak crown {i}"),
            o + DVec3::new(dx, dy, dz),
            Quat::IDENTITY,
            Vec3::new(1.0, 0.82, 1.0),
            Shape::Sphere {
                radius: r as f32,
                segments: 0,
            },
            StandardMaterial::hex(oaks[i % oaks.len()]).with_roughness(0.85),
        );
    }
}

/// The hawthorn on the balk (SHOT-ONLY), white with May blossom.
fn bd_thorn(world: &mut World) {
    let t = BD_THORN;
    let leaf = StandardMaterial::hex(0x3c5a28).with_roughness(0.85);
    for (i, (dx, y, dz, r)) in [
        (0.0, 0.55, 0.0, 0.5),
        (0.25, 0.95, -0.1, 0.4),
        (-0.22, 0.85, 0.15, 0.36),
    ]
    .into_iter()
    .enumerate()
    {
        necro_part(
            world,
            &format!("Bd land thorn {i}"),
            t + DVec3::new(dx, y, dz),
            Quat::IDENTITY,
            Vec3::new(1.0, 0.9, 1.0),
            Shape::Sphere {
                radius: r,
                segments: 0,
            },
            leaf,
        );
    }
    let bloom = StandardMaterial::hex(0xf2eee2).with_roughness(0.8);
    for i in 0..26 {
        let a = i as f64 * 2.399;
        let up = 0.45 + (i % 5) as f64 * 0.13;
        let r = 0.42 - (up - 0.45) * 0.25;
        necro_part(
            world,
            &format!("Bd land thorn bloom {i}"),
            t + DVec3::new(a.cos() * r, up + 0.08, a.sin() * r),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::Sphere {
                radius: 0.08,
                segments: 0,
            },
            bloom,
        );
    }
}

/// The meadow beyond the yard and what is on it (SHOT-ONLY), the same before this round:
/// grass in three pieces round the stream, tracks to the oak, along the barley's head and
/// down the old way to the ford, the barley strips, the oak, the thorn, the stream with its
/// banks and the ford's gravel, trees along the water and woods round about.
pub(super) fn bd_props_base(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Bd land meadow 1").is_some() {
        return;
    }
    let preset = |p: MaterialPreset| StandardMaterial::preset(p).with_triplanar_world();
    let (n, s) = (BD_STREAM_Z - BD_STREAM_HALF, BD_STREAM_Z + BD_STREAM_HALF);
    // The meadow in tiles of at most 30 metres (one plane hundreds of metres across goes
    // unseen), round the yard and the green, either side of the stream.
    let mut tile = 0;
    for (x, z) in [
        ((19.9, 160.0), (-70.0, 20.4)),
        ((-70.0, 160.0), (20.4, n)),
        ((-70.0, 160.0), (s, 160.0)),
    ] {
        let nx = ((x.1 - x.0) / 30.0_f64).ceil() as usize;
        let nz = ((z.1 - z.0) / 30.0_f64).ceil() as usize;
        let (wx, wz) = ((x.1 - x.0) / nx as f64, (z.1 - z.0) / nz as f64);
        for i in 0..nx {
            for k in 0..nz {
                tile += 1;
                let x0 = x.0 + wx * i as f64;
                let z0 = z.0 + wz * k as f64;
                bd_ground(
                    world,
                    &format!("Bd land meadow {tile}"),
                    (x0, x0 + wx),
                    (z0, z0 + wz),
                    0.03,
                    preset(MaterialPreset::Grass),
                );
            }
        }
    }
    let way = |x: f64, z: f64, w: f64, l: f64, along_x: bool| {
        if along_x {
            ((x - l * 0.5, x + l * 0.5), (z - w * 0.5, z + w * 0.5))
        } else {
            ((x - w * 0.5, x + w * 0.5), (z - l * 0.5, z + l * 0.5))
        }
    };
    for (i, (x, z, w, l, along_x)) in [
        (25.6, 14.7, 1.6, 11.4, true),
        (35.6, 21.9, 1.6, 13.0, false),
        (36.0, BD_HEADLAND_Z, 2.0, 32.0, true),
        (BD_WAY_X, 40.95, 1.8, 21.1, false),
        (BD_WAY_X, 76.0, 1.8, 40.8, false),
    ]
    .into_iter()
    .enumerate()
    {
        let (xs, zs) = way(x, z, w, l, along_x);
        bd_ground(
            world,
            &format!("Bd land track {}", i + 1),
            xs,
            zs,
            0.036,
            preset(MaterialPreset::ForestSoil),
        );
    }
    // The strips: a ploughed bed each, five ridges of young barley from a little below the
    // head (the plough turned short of the stone).
    let barley = [0x3c5421, 0x435a24, 0x36491d, 0x475e27];
    for (k, (x0, x1)) in BD_STRIPS.into_iter().enumerate() {
        bd_ground(
            world,
            &format!("Bd land strip {}", k + 1),
            (x0, x1),
            BD_STRIP_Z,
            0.04,
            preset(MaterialPreset::ForestSoil),
        );
        let ridges = 5;
        let w = (x1 - x0) / ridges as f64;
        let (z0, z1) = (BD_RIDGE_Z0, BD_STRIP_Z.1);
        let l = (z1 - z0) / 3.0;
        for r in 0..ridges {
            for q in 0..3 {
                let h = 0.26 + ((k * 7 + r * 3 + q * 5) % 4) as f64 * 0.025;
                necro_part(
                    world,
                    &format!("Bd land barley {}{}{}", k + 1, r + 1, q + 1),
                    DVec3::new(
                        x0 + w * (r as f64 + 0.5),
                        0.03 + h * 0.5,
                        z0 + l * (q as f64 + 0.5),
                    ),
                    Quat::IDENTITY,
                    Vec3::ONE,
                    Shape::RoundedCuboid {
                        size: [(w * 0.8) as f32, h as f32, (l - 0.05) as f32],
                        radius: 0.11,
                        segments: 0,
                    },
                    StandardMaterial::hex(barley[(k + r + q) % 4]).with_roughness(0.95),
                );
            }
        }
    }
    bd_oak(world);
    bd_thorn(world);
    // The stream: banks of earth half under the water, a bed, the ford's gravel shallows
    // where the old way crosses, and the water.
    for k in 0..8 {
        let x = -70.0 + 28.75 * (k as f64 + 0.5);
        for (i, z) in [n, s].into_iter().enumerate() {
            necro_part(
                world,
                &format!("Bd land bank {}{}", k + 1, i + 1),
                DVec3::new(x, -0.2, z),
                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                Vec3::new(0.25, 1.0, 1.0),
                Shape::Capsule {
                    radius: 1.0,
                    height: 30.0,
                    segments: 0,
                },
                preset(MaterialPreset::ForestSoil),
            );
        }
        bd_ground(
            world,
            &format!("Bd land stream bed {}", k + 1),
            (x - 14.4, x + 14.4),
            (n - 0.5, s + 0.5),
            -0.85,
            preset(MaterialPreset::Gravel),
        );
    }
    bd_ground(
        world,
        "Bd land ford shallows",
        (BD_WAY_X - 2.2, BD_WAY_X + 2.2),
        (n - 0.3, s + 0.3),
        -0.3,
        preset(MaterialPreset::Gravel),
    );
    fish_water(
        world,
        "Bd land stream",
        DVec3::new(45.0, FISH_WATER_Y, BD_STREAM_Z),
        engine_water::WaterExtent::Rect {
            half_size: [115.0, (BD_STREAM_HALF + 0.4) as f32],
        },
        engine_water::WaterOptics::stream(),
        [0.45, 0.0],
    );
    // The willow on the near bank, alders along the water.
    for (i, (x, z, h)) in [
        (19.6, 50.9, 6.0),
        (31.2, 51.0, 5.2),
        (7.5, 50.8, 5.6),
        (15.8, 56.6, 5.4),
        (29.4, 56.9, 6.2),
        (41.0, 56.5, 5.0),
        (47.0, 50.9, 5.8),
    ]
    .into_iter()
    .enumerate()
    {
        bd_tree(
            world,
            &format!("Bd land alder {}", i + 1),
            DVec3::new(x, 0.0, z),
            h,
            true,
        );
    }
    // Woods round the fields: east beyond the strips, north beyond the oak, south over the
    // water; a lone ash at the headland's end.
    let mut trees: Vec<(f64, f64, f64)> = Vec::new();
    for (i, z) in [-10.0, -2.5, 5.0, 12.0, 19.5, 27.0, 34.5, 42.0, 49.0]
        .into_iter()
        .enumerate()
    {
        trees.push((66.0 + (i % 3) as f64 * 3.1, z, 7.0 + (i % 4) as f64 * 0.9));
    }
    for (i, x) in [24.0, 31.0, 38.5, 46.0, 53.0, 60.0].into_iter().enumerate() {
        trees.push((x, -9.0 - (i % 2) as f64 * 3.4, 6.5 + (i % 3) as f64 * 1.0));
    }
    for (i, x) in [-6.0, 4.0, 14.0, 25.0, 36.0, 47.0, 58.0]
        .into_iter()
        .enumerate()
    {
        trees.push((x, 78.0 + (i % 3) as f64 * 3.0, 7.5 + (i % 2) as f64 * 1.3));
    }
    trees.push((20.4, 26.9, 6.2));
    trees.push((52.0, 24.0, 5.6));
    for (i, (x, z, h)) in trees.into_iter().enumerate() {
        bd_tree(
            world,
            &format!("Bd land tree {}", i + 1),
            DVec3::new(x, 0.0, z),
            h,
            false,
        );
    }
    bd_stone(world, false);
    bd_hedge(world, false);
}

/// The long field's stone (SHOT-ONLY): crept into Ostrow's barley, a pale scar on the balk
/// by the thorn where it stood; `set` back by the thorn, fresh earth where it was.
fn bd_stone(world: &mut World, set: bool) {
    arms_despawn(world, "Bd merestone");
    let (at, was) = if set {
        (BD_STONE_TRUE, BD_STONE_CREPT)
    } else {
        (BD_STONE_CREPT, BD_STONE_TRUE)
    };
    necro_part(
        world,
        "Bd merestone",
        at + DVec3::Y * 0.2,
        Quat::from_rotation_y(0.3),
        Vec3::ONE,
        Shape::Rock {
            size: [0.48, 1.0, 0.32],
            seed: 72,
            detail: 0,
        },
        StandardMaterial::preset(engine::render::MaterialPreset::Rock).with_triplanar_world(),
    );
    necro_part(
        world,
        "Bd merestone scar",
        was + DVec3::Y * 0.047,
        Quat::IDENTITY,
        Vec3::new(1.0, 1.0, 0.75),
        Shape::Cylinder {
            radius: 0.3,
            height: 0.008,
            segments: 0,
        },
        StandardMaterial::hex(if set { 0x4a3a28 } else { 0xb4a27a }).with_roughness(1.0),
    );
}

/// The new hedge across the old way (SHOT-ONLY): thorn brush between stakes and a rail;
/// `down` the middle torn out and thrown aside, the way open.
fn bd_hedge(world: &mut World, down: bool) {
    use engine::render::MaterialPreset;
    arms_despawn(world, "Bd hedge");
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let brush = [0x4b5a2c, 0x5a6634, 0x3f5028];
    let (x0, x1) = BD_HEDGE_X;
    let z = BD_HEDGE_Z;
    let n = 16;
    let step = (x1 - x0) / n as f64;
    let gap = |x: f64| down && (x - BD_WAY_X).abs() < 2.4;
    for i in 0..n {
        let x = x0 + step * (i as f64 + 0.5);
        let j = ((i * 7919) % 13) as f64 / 13.0 - 0.5;
        let m = StandardMaterial::hex(brush[i % 3]).with_roughness(0.9);
        if gap(x) {
            let side = if x < BD_WAY_X { -1.0 } else { 1.0 };
            necro_part(
                world,
                &format!("Bd hedge brush {i}"),
                DVec3::new(x + side * (1.3 + j.abs()), 0.16, z + 1.2 + j * 1.4),
                Quat::from_rotation_y(j as f32 * 2.0) * Quat::from_rotation_z(0.3 * side as f32),
                Vec3::new(1.5, 0.35, 0.85),
                Shape::Sphere {
                    radius: 0.42,
                    segments: 0,
                },
                StandardMaterial::hex(0x5c5634).with_roughness(0.95),
            );
        } else {
            necro_part(
                world,
                &format!("Bd hedge brush {i}"),
                DVec3::new(x, 0.42, z + j * 0.12),
                Quat::IDENTITY,
                Vec3::new(1.0, 1.0, 0.8),
                Shape::Sphere {
                    radius: 0.44,
                    segments: 0,
                },
                m,
            );
            necro_part(
                world,
                &format!("Bd hedge brush top {i}"),
                DVec3::new(x + j * 0.2, 0.76, z),
                Quat::IDENTITY,
                Vec3::new(1.0, 0.8, 0.75),
                Shape::Sphere {
                    radius: 0.32,
                    segments: 0,
                },
                m,
            );
        }
        if i % 2 == 0 {
            let at = DVec3::new(x0 + step * i as f64 + 0.1, 0.0, z + 0.32);
            if gap(at.x) {
                // A stake pulled and thrown down on the way.
                sa_rod(
                    world,
                    &format!("Bd hedge stake {i}"),
                    DVec3::new(at.x - 0.4, 0.04, z + 1.9 + j),
                    DVec3::new(at.x + 0.5, 0.04, z + 1.6 + j),
                    0.035,
                    wood,
                );
            } else {
                sa_rod(
                    world,
                    &format!("Bd hedge stake {i}"),
                    at,
                    at + DVec3::Y * 1.0,
                    0.035,
                    wood,
                );
            }
        }
    }
    let rail = |world: &mut World, name: &str, a: f64, b: f64| {
        sa_rod(
            world,
            name,
            DVec3::new(a, 0.78, z + 0.32),
            DVec3::new(b, 0.78, z + 0.32),
            0.025,
            StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world(),
        );
    };
    if down {
        rail(world, "Bd hedge rail west", x0, BD_WAY_X - 2.4);
        rail(world, "Bd hedge rail east", BD_WAY_X + 2.4, x1);
        sa_rod(
            world,
            "Bd hedge rail broken",
            DVec3::new(BD_WAY_X - 1.6, 0.05, z + 2.3),
            DVec3::new(BD_WAY_X + 1.2, 0.3, z + 1.4),
            0.025,
            wood,
        );
    } else {
        rail(world, "Bd hedge rail", x0, x1);
    }
}

/// Who carries what on the walk (SHOT-ONLY): the keeper the cross, two banners, the bells;
/// Halfbell's keeper their cross and one banner.
const BD_CARRY: [(&str, &str); 7] = [
    ("Mother Agnet", "cross"),
    ("Garr Holm", "banner red"),
    ("Harl Brand", "banner blue"),
    ("Pell Wainer", "bell"),
    ("Edric Holm", "bell"),
    ("Imke Dunmore", "cross"),
    ("Pim Hale", "banner green"),
];

/// Where `who` stands, faces and has their right hand (none when parked off-shot).
fn bd_frame(world: &mut World, who: &str) -> Option<(DVec3, DVec3, DVec3, Quat)> {
    let e = named_entity(world, who)?;
    let t = world.get::<Transform>(e)?;
    if t.translation.y < -100.0 {
        return None;
    }
    let fwd = (t.rotation * Vec3::NEG_Z).as_dvec3();
    let right = (t.rotation * Vec3::X).as_dvec3();
    Some((t.translation, fwd, right, t.rotation))
}

/// The walk's cross, banners and bells in their bearers' hands (SHOT-ONLY), the crosses
/// dipped when `lowered`; the willow wands in Fenwick Marsh's hand when `wands`.
fn bd_carry(world: &mut World, lowered: bool, wands: bool) {
    use engine::render::MaterialPreset;
    arms_despawn(world, "Bd walk");
    if case_before(world) {
        return;
    }
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let gilt = StandardMaterial::hex(0xd0a640)
        .with_metallic(0.7)
        .with_roughness(0.35);
    for (who, what) in BD_CARRY {
        let Some((feet, fwd, right, rot)) = bd_frame(world, who) else {
            continue;
        };
        let name = |part: &str| format!("Bd walk {who} {part}");
        match what {
            "cross" => {
                let up = if lowered {
                    (fwd * 0.8 + DVec3::Y * 0.6).normalize()
                } else {
                    DVec3::Y
                };
                let foot = feet + right * 0.34 + fwd * 0.14 + DVec3::Y * 0.22;
                let top = foot + up * 1.6;
                sa_rod(world, &name("cross staff"), foot, top, 0.022, wood);
                sa_rod(
                    world,
                    &name("cross upright"),
                    top,
                    top + up * 0.36,
                    0.026,
                    gilt,
                );
                let arm = top + up * 0.24;
                sa_rod(
                    world,
                    &name("cross arm"),
                    arm - right * 0.14,
                    arm + right * 0.14,
                    0.024,
                    gilt,
                );
            }
            banner if banner.starts_with("banner") => {
                let cloth = match banner {
                    "banner red" => 0x8e2222,
                    "banner blue" => 0x27407a,
                    _ => 0x2f5a2c,
                };
                let foot = feet + right * 0.34 + fwd * 0.1 + DVec3::Y * 0.2;
                let top = foot + DVec3::Y * 1.9;
                sa_rod(world, &name("banner staff"), foot, top, 0.02, wood);
                sa_rod(
                    world,
                    &name("banner bar"),
                    top - DVec3::Y * 0.06 - right * 0.32,
                    top - DVec3::Y * 0.06 + right * 0.32,
                    0.014,
                    wood,
                );
                let mid = top - DVec3::Y * 0.42 + fwd * 0.03;
                necro_part(
                    world,
                    &name("banner cloth"),
                    mid,
                    rot,
                    Vec3::ONE,
                    Shape::Cuboid {
                        size: [0.6, 0.68, 0.015],
                    },
                    StandardMaterial::hex(cloth).with_roughness(0.9),
                );
                // A gold cross worked on the cloth.
                for (k, size) in [[0.07, 0.42, 0.01], [0.32, 0.07, 0.01]]
                    .into_iter()
                    .enumerate()
                {
                    necro_part(
                        world,
                        &name(&format!("banner mark {k}")),
                        mid + fwd * 0.012 + DVec3::Y * if k == 1 { 0.07 } else { 0.0 },
                        rot,
                        Vec3::ONE,
                        Shape::Cuboid { size },
                        gilt,
                    );
                }
            }
            "bell" => {
                let hand = feet + right * 0.33 + fwd * 0.22 + DVec3::Y * 0.66;
                necro_part(
                    world,
                    &name("bell"),
                    hand,
                    Quat::IDENTITY,
                    Vec3::ONE,
                    Shape::Cone {
                        radius: 0.055,
                        height: 0.09,
                        segments: 0,
                    },
                    StandardMaterial::hex(0xa8843c)
                        .with_metallic(0.8)
                        .with_roughness(0.3),
                );
                sa_rod(
                    world,
                    &name("bell handle"),
                    hand + DVec3::Y * 0.04,
                    hand + DVec3::Y * 0.14,
                    0.012,
                    wood,
                );
            }
            _ => {}
        }
    }
    if wands && let Some((feet, fwd, right, _)) = bd_frame(world, "Fenwick Marsh") {
        let hand = feet + right * 0.3 + fwd * 0.2 + DVec3::Y * 0.62;
        let leaf = StandardMaterial::hex(0x6e8a3a).with_roughness(0.85);
        for k in 0..3 {
            let tip = hand
                + fwd * 0.62
                + DVec3::Y * (0.32 + k as f64 * 0.07)
                + right * ((k as f64 - 1.0) * 0.07);
            sa_rod(
                world,
                &format!("Bd walk wand {k}"),
                hand,
                tip,
                0.012,
                StandardMaterial::hex(0x7a7a44).with_roughness(0.8),
            );
            necro_part(
                world,
                &format!("Bd walk wand leaves {k}"),
                tip,
                Quat::IDENTITY,
                Vec3::new(1.0, 1.6, 1.0),
                Shape::Sphere {
                    radius: 0.05,
                    segments: 0,
                },
                leaf,
            );
        }
    }
}

/// The bread and ale on a cloth by the shrine (SHOT-ONLY).
fn bd_feast(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Bd feast cloth").is_some() || case_before(world) {
        return;
    }
    let c = BD_CLOTH;
    necro_part(
        world,
        "Bd feast cloth",
        c + DVec3::Y * 0.03,
        Quat::from_rotation_y(0.2),
        Vec3::ONE,
        Shape::Cuboid {
            size: [1.5, 0.01, 0.95],
        },
        StandardMaterial::hex(0xe6dfcc).with_roughness(0.95),
    );
    let bread = StandardMaterial::hex(0x9a6a34).with_roughness(0.8);
    for (i, (dx, dz)) in [(-0.45, -0.2), (-0.2, 0.22), (0.3, -0.25), (0.5, 0.15)]
        .into_iter()
        .enumerate()
    {
        necro_part(
            world,
            &format!("Bd feast loaf {i}"),
            c + DVec3::new(dx, 0.08, dz),
            Quat::from_rotation_y(i as f32),
            Vec3::new(1.3, 0.6, 1.0),
            Shape::Sphere {
                radius: 0.085,
                segments: 0,
            },
            bread,
        );
    }
    let pot = StandardMaterial::hex(0x8a5a3a).with_roughness(0.7);
    for (i, (dx, dz, r, h)) in [
        (0.05, -0.05, 0.06, 0.2),
        (0.18, 0.28, 0.05, 0.17),
        (-0.55, 0.25, 0.03, 0.06),
        (0.62, -0.32, 0.03, 0.06),
        (-0.1, -0.33, 0.03, 0.06),
    ]
    .into_iter()
    .enumerate()
    {
        necro_part(
            world,
            &format!("Bd feast pot {i}"),
            c + DVec3::new(dx, 0.035 + h * 0.5, dz),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::Cylinder {
                radius: r,
                height: h as f32,
                segments: 0,
            },
            pot,
        );
    }
    necro_part(
        world,
        "Bd feast cheese",
        c + DVec3::new(-0.15, 0.07, -0.05),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cylinder {
            radius: 0.11,
            height: 0.07,
            segments: 0,
        },
        StandardMaterial::hex(0xd8c070).with_roughness(0.7),
    );
    necro_part(
        world,
        "Bd feast cask",
        c + DVec3::new(1.05, 0.24, 0.1),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cylinder {
            radius: 0.2,
            height: 0.48,
            segments: 0,
        },
        StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world(),
    );
}

/// Where the walk stands at each station (SHOT-ONLY: their walks between skipped), what they
/// face, and the player.
struct BdSpot {
    folk: &'static [(&'static str, DVec3)],
    face: DVec3,
    /// Those who face someone else, and whom.
    turned: &'static [(&'static str, DVec3)],
    me: DVec3,
    me_face: DVec3,
}

const BD_AT_CROSS: BdSpot = BdSpot {
    folk: &[
        ("Pell Wainer", DVec3::new(16.4, 0.0, 14.0)),
        ("Edric Holm", DVec3::new(16.4, 0.0, 15.4)),
        ("Garr Holm", DVec3::new(14.9, 0.0, 13.9)),
        ("Harl Brand", DVec3::new(14.9, 0.0, 15.5)),
        ("Mother Agnet", DVec3::new(13.4, 0.0, 14.7)),
        ("Aldous Penn", DVec3::new(11.9, 0.0, 14.0)),
        ("Fenwick Marsh", DVec3::new(11.9, 0.0, 15.4)),
        ("Kit Fenn", DVec3::new(10.4, 0.0, 14.1)),
        ("Ostrow", DVec3::new(10.4, 0.0, 15.5)),
        ("Corin Wainer", DVec3::new(9.0, 0.0, 14.8)),
    ],
    face: DVec3::new(30.0, 0.0, 14.7),
    turned: &[("Mother Agnet", DVec3::new(9.0, 0.0, 14.7))],
    me: DVec3::new(12.6, 0.6, 16.7),
    me_face: DVec3::new(13.4, 0.6, 14.7),
};

/// Under the oak: the keeper by the trunk, the walk in a horseshoe open to the south.
const BD_AT_OAK: BdSpot = BdSpot {
    folk: &[
        ("Mother Agnet", DVec3::new(32.6, 0.0, 12.4)),
        ("Garr Holm", DVec3::new(30.2, 0.0, 12.4)),
        ("Pell Wainer", DVec3::new(29.9, 0.0, 13.6)),
        ("Aldous Penn", DVec3::new(30.2, 0.0, 14.8)),
        ("Corin Wainer", DVec3::new(30.8, 0.0, 15.9)),
        ("Edric Holm", DVec3::new(34.9, 0.0, 12.6)),
        ("Harl Brand", DVec3::new(35.2, 0.0, 13.8)),
        ("Ostrow", DVec3::new(34.9, 0.0, 15.0)),
        ("Fenwick Marsh", DVec3::new(34.0, 0.0, 15.9)),
        ("Kit Fenn", DVec3::new(33.1, 0.0, 16.45)),
    ],
    face: DVec3::new(32.6, 0.0, 12.4),
    turned: &[
        ("Mother Agnet", DVec3::new(32.6, 0.0, 16.0)),
        ("Fenwick Marsh", DVec3::new(33.1, 0.0, 16.45)),
        ("Kit Fenn", DVec3::new(32.3, 0.0, 17.2)),
    ],
    me: DVec3::new(30.9, 0.6, 16.6),
    me_face: DVec3::new(32.6, 0.6, 12.4),
};

const BD_AT_STONE: BdSpot = BdSpot {
    folk: &[
        ("Fenwick Marsh", DVec3::new(40.6, 0.0, 30.5)),
        ("Ostrow", DVec3::new(42.75, 0.0, 30.95)),
        ("Mother Agnet", DVec3::new(38.9, 0.0, 28.6)),
        ("Aldous Penn", DVec3::new(37.8, 0.0, 29.6)),
        ("Garr Holm", DVec3::new(37.5, 0.0, 28.4)),
        ("Harl Brand", DVec3::new(36.4, 0.0, 29.6)),
        ("Corin Wainer", DVec3::new(36.6, 0.0, 28.3)),
        ("Kit Fenn", DVec3::new(43.8, 0.0, 29.4)),
        ("Pell Wainer", DVec3::new(44.6, 0.0, 30.4)),
        ("Edric Holm", DVec3::new(45.2, 0.0, 29.1)),
    ],
    face: BD_STONE_CREPT,
    turned: &[("Fenwick Marsh", DVec3::new(41.9, 0.0, 29.9))],
    me: DVec3::new(41.9, 0.6, 29.9),
    me_face: DVec3::new(40.6, 0.6, 30.5),
};

/// The stone set back by the thorn: the keeper's cross raised beside it for the curse.
const BD_AT_SET: BdSpot = BdSpot {
    folk: &[
        ("Mother Agnet", DVec3::new(39.9, 0.0, 30.9)),
        ("Fenwick Marsh", DVec3::new(37.5, 0.0, 30.5)),
        ("Ostrow", DVec3::new(39.7, 0.0, 31.9)),
        ("Aldous Penn", DVec3::new(36.9, 0.0, 29.3)),
        ("Garr Holm", DVec3::new(37.9, 0.0, 28.6)),
        ("Harl Brand", DVec3::new(42.8, 0.0, 29.6)),
        ("Corin Wainer", DVec3::new(36.2, 0.0, 28.4)),
        ("Kit Fenn", DVec3::new(41.4, 0.0, 30.2)),
        ("Pell Wainer", DVec3::new(36.3, 0.0, 30.8)),
        ("Edric Holm", DVec3::new(42.2, 0.0, 31.0)),
    ],
    face: BD_STONE_TRUE,
    turned: &[],
    me: DVec3::new(40.9, 0.6, 29.2),
    me_face: DVec3::new(38.55, 0.6, 31.15),
};

const BD_AT_HEDGE: BdSpot = BdSpot {
    folk: &[
        ("Fenwick Marsh", DVec3::new(24.0, 0.0, 37.85)),
        ("Aldous Penn", DVec3::new(22.4, 0.0, 37.4)),
        ("Mother Agnet", DVec3::new(22.9, 0.0, 36.0)),
        ("Kit Fenn", DVec3::new(26.8, 0.0, 37.9)),
        ("Pell Wainer", DVec3::new(20.9, 0.0, 38.0)),
        ("Edric Holm", DVec3::new(28.4, 0.0, 38.2)),
        ("Garr Holm", DVec3::new(19.8, 0.0, 36.4)),
        ("Harl Brand", DVec3::new(24.6, 0.0, 35.0)),
        ("Ostrow", DVec3::new(28.4, 0.0, 37.6)),
        ("Corin Wainer", DVec3::new(20.6, 0.0, 37.6)),
    ],
    face: DVec3::new(24.0, 0.0, BD_HEDGE_Z),
    turned: &[
        ("Fenwick Marsh", DVec3::new(25.4, 0.0, 37.1)),
        ("Aldous Penn", DVec3::new(24.0, 0.0, 37.85)),
    ],
    me: DVec3::new(25.4, 0.6, 37.1),
    me_face: DVec3::new(24.0, 0.6, 37.85),
};

/// The hedge thrown down: the boys and Garr in the gap with the brush.
const BD_AT_DOWN: BdSpot = BdSpot {
    folk: &[
        ("Kit Fenn", DVec3::new(24.0, 0.0, 39.0)),
        ("Pell Wainer", DVec3::new(22.8, 0.0, 39.3)),
        ("Garr Holm", DVec3::new(25.3, 0.0, 39.25)),
        ("Fenwick Marsh", DVec3::new(23.4, 0.0, 37.4)),
        ("Aldous Penn", DVec3::new(21.0, 0.0, 36.6)),
        ("Mother Agnet", DVec3::new(22.9, 0.0, 36.0)),
        ("Edric Holm", DVec3::new(27.6, 0.0, 37.4)),
        ("Harl Brand", DVec3::new(24.6, 0.0, 35.0)),
        ("Ostrow", DVec3::new(27.2, 0.0, 38.4)),
        ("Corin Wainer", DVec3::new(20.6, 0.0, 37.6)),
    ],
    face: DVec3::new(24.0, 0.0, 40.0),
    turned: &[
        ("Kit Fenn", DVec3::new(24.9, 0.0, 40.0)),
        ("Pell Wainer", DVec3::new(22.6, 0.0, 40.3)),
        ("Garr Holm", DVec3::new(25.6, 0.0, 40.2)),
        ("Aldous Penn", DVec3::new(18.0, 0.0, 36.0)),
    ],
    me: DVec3::new(26.4, 0.6, 37.5),
    me_face: DVec3::new(24.0, 0.6, 39.0),
};

const BD_AT_FORD: BdSpot = BdSpot {
    folk: &[
        ("Mother Agnet", DVec3::new(23.3, 0.0, 47.5)),
        ("Fenwick Marsh", DVec3::new(22.2, 0.0, 47.3)),
        ("Aldous Penn", DVec3::new(21.2, 0.0, 47.0)),
        ("Ostrow", DVec3::new(20.2, 0.0, 47.5)),
        ("Garr Holm", DVec3::new(22.6, 0.0, 46.0)),
        ("Harl Brand", DVec3::new(24.1, 0.0, 45.9)),
        ("Corin Wainer", DVec3::new(21.4, 0.0, 45.8)),
        ("Kit Fenn", DVec3::new(24.9, 0.0, 46.9)),
        ("Pell Wainer", DVec3::new(20.6, 0.0, 46.2)),
        ("Edric Holm", DVec3::new(25.3, 0.0, 46.0)),
        ("Imke Dunmore", DVec3::new(23.4, 0.0, 50.1)),
        ("Pim Hale", DVec3::new(22.0, 0.0, 50.5)),
        ("Corran Pike", DVec3::new(24.8, 0.0, 50.4)),
    ],
    face: DVec3::new(23.4, 0.0, 51.0),
    turned: &[
        ("Imke Dunmore", DVec3::new(23.4, 0.0, 46.0)),
        ("Pim Hale", DVec3::new(22.0, 0.0, 46.0)),
        ("Corran Pike", DVec3::new(24.8, 0.0, 46.0)),
    ],
    me: DVec3::new(25.9, 0.6, 47.9),
    me_face: DVec3::new(23.3, 0.6, 47.5),
};

/// One gospel for both: the two keepers either side of the stone, the crosses dipped.
const BD_AT_FOOT: BdSpot = BdSpot {
    folk: &[
        ("Mother Agnet", DVec3::new(23.5, 0.0, 48.2)),
        ("Imke Dunmore", DVec3::new(23.5, 0.0, 49.3)),
        ("Fenwick Marsh", DVec3::new(22.2, 0.0, 47.3)),
        ("Aldous Penn", DVec3::new(21.2, 0.0, 47.0)),
        ("Ostrow", DVec3::new(20.2, 0.0, 47.5)),
        ("Garr Holm", DVec3::new(22.6, 0.0, 46.0)),
        ("Harl Brand", DVec3::new(24.1, 0.0, 45.9)),
        ("Corin Wainer", DVec3::new(21.4, 0.0, 45.8)),
        ("Kit Fenn", DVec3::new(24.9, 0.0, 46.9)),
        ("Pell Wainer", DVec3::new(20.6, 0.0, 46.2)),
        ("Edric Holm", DVec3::new(25.3, 0.0, 46.0)),
        ("Pim Hale", DVec3::new(21.6, 0.0, 50.3)),
        ("Corran Pike", DVec3::new(26.2, 0.0, 50.2)),
    ],
    face: BD_FORD_STONE,
    turned: &[
        ("Mother Agnet", DVec3::new(23.5, 0.0, 50.0)),
        ("Imke Dunmore", DVec3::new(23.5, 0.0, 47.0)),
    ],
    me: DVec3::new(25.9, 0.6, 47.9),
    me_face: BD_FORD_STONE,
};

/// Back at the cross: the walk round the cloth, open toward the camera.
const BD_AT_HOME: BdSpot = BdSpot {
    folk: &[
        ("Ostrow", DVec3::new(12.45, 0.0, 16.99)),
        ("Kit Fenn", DVec3::new(12.15, 0.0, 17.56)),
        ("Edric Holm", DVec3::new(11.63, 0.0, 17.97)),
        ("Pell Wainer", DVec3::new(11.0, 0.0, 18.1)),
        ("Fenwick Marsh", DVec3::new(10.37, 0.0, 17.97)),
        ("Harl Brand", DVec3::new(9.85, 0.0, 17.56)),
        ("Aldous Penn", DVec3::new(9.55, 0.0, 16.99)),
        ("Corin Wainer", DVec3::new(9.53, 0.0, 16.35)),
        ("Garr Holm", DVec3::new(9.77, 0.0, 15.75)),
        ("Mother Agnet", DVec3::new(10.37, 0.0, 15.24)),
    ],
    face: BD_CLOTH,
    turned: &[],
    me: DVec3::new(12.8, 0.6, 16.2),
    me_face: BD_CLOTH,
};

/// The walk put at `spot` (SHOT-ONLY), everyone else parked and errands off, the cross,
/// banners and bells in hand. Before this round nobody walks: the place is empty but for the
/// player.
fn bd_put(world: &mut World, spot: &BdSpot, lowered: bool, wands: bool) -> bool {
    fence_put_player(world, spot.me, spot.me_face);
    if case_before(world) {
        necro_park(world, &[]);
        return true;
    }
    let keep: Vec<&str> = spot.folk.iter().map(|(n, _)| *n).collect();
    necro_park(world, &keep);
    for (who, at) in spot.folk {
        let face = spot
            .turned
            .iter()
            .find(|(n, _)| n == who)
            .map_or(spot.face, |(_, f)| *f);
        stranger_put(world, who, *at, face);
    }
    offices_keep(world, &keep);
    bd_carry(world, lowered, wands);
    true
}

fn bd_api(world: &mut World, args: Value) -> Value {
    call_api(world, "story.bounds", args).unwrap_or(Value::Null)
}

fn bd_quiet(world: &mut World, quiet: bool) {
    bd_api(world, json!({"act": "quiet", "quiet": quiet}));
}

fn bd_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        BD_YARN
    }
}

/// The sky at `hour` of a Rogation Monday in mid-May (an English latitude, as in R71).
fn bd_sky(world: &mut World, hour: f64) {
    let climate = world
        .resource::<TypeRegistry>()
        .resource("Climate")
        .map(|r| r.patch);
    if let Some(patch) = climate {
        let _ = patch(world, json!({"latitude_deg": 52.0}));
    }
    let sky = world
        .resource::<TypeRegistry>()
        .resource("Sky")
        .map(|r| r.patch);
    if let Some(patch) = sky {
        let _ = patch(
            world,
            json!({"hour": hour, "day_of_year": 132.0, "hours_per_second": 0.0}),
        );
    }
}

/// A jump (once per moment) to `hour` of `day`: the story stopped and hushed, the walk held
/// till the folk are put, the sky at the hour.
fn bd_jump(world: &mut World, day: u64, hour: f64) {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    bd_quiet(world, true);
    bd_api(world, json!({"act": "hush"}));
    purge_pass_until(world, day as f64 * 24.0 + hour);
    bd_sky(world, hour);
    stranger_settle(world);
}

/// Two days before the walk (once): Mother Agnet by the shrine, the player before her.
fn bd_morning(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        necro_park(world, &["Mother Agnet"]);
        stranger_put(world, "Mother Agnet", SA_AGNET_SHRINE, SA_AT_SHRINE);
        offices_keep(world, &["Mother Agnet"]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    fence_put_player(world, SA_AT_SHRINE, SA_AGNET_SHRINE + DVec3::Y * 0.6);
    let file = bd_file(world);
    fence_talk(world, "Mother Agnet", file);
    world.resource_mut::<OfficesShot>().with = "Mother Agnet".into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The walk's stations in order, and where each puts the walk.
const BD_SPOTS: [&BdSpot; 6] = [
    &BD_AT_CROSS,
    &BD_AT_OAK,
    &BD_AT_STONE,
    &BD_AT_HEDGE,
    &BD_AT_FORD,
    &BD_AT_HOME,
];

/// Station `i`'s hour on the walk's day (once): the jump, the walk put there, and the walk
/// let go on to reach it.
fn bd_station(world: &mut World, i: usize) -> bool {
    static AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    if AT.load(std::sync::atomic::Ordering::SeqCst) <= i {
        AT.store(i + 1, std::sync::atomic::Ordering::SeqCst);
        bd_jump(world, BD_DAY, 8.02 + i as f64);
        if i == 5 {
            bd_feast(world);
        }
        bd_put(world, BD_SPOTS[i], false, false);
    }
    if !stranger_settled(world) {
        return false;
    }
    bd_put(world, BD_SPOTS[i], false, false);
    bd_quiet(world, false);
    case_show(world, None)
}

/// The walk at station `i` once it is reached and its barks begun: put back after the
/// errands the walk gave them (the walk held, its talk still to come).
fn bd_at(world: &mut World, spot: &BdSpot, wands: bool, panel: bool) -> bool {
    let pending = bd_api(world, json!({}))["pending"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if pending.is_empty() {
        bd_quiet(world, true);
    }
    bd_put(world, spot, false, wands);
    case_show(world, if panel { Some("bounds") } else { None })
}

/// Kit Fenn switched: bent under the wands, Fenwick Marsh over them.
fn bd_ow(world: &mut World) -> bool {
    bd_put(world, &BD_AT_OAK, false, true);
    if let Some(e) = named_entity(world, "Kit Fenn")
        && let Some(mut t) = world.get_mut::<Transform>(e)
    {
        t.rotation *= Quat::from_rotation_x(-0.6);
    }
    case_mark(world)
}

/// Up you go: the player held flat over the stone by Garr Holm and Ostrow, and down.
fn bd_bumped(world: &mut World) -> bool {
    bd_put(world, &BD_AT_STONE, false, false);
    let s = BD_STONE_CREPT;
    stranger_put(world, "Garr Holm", s - DVec3::X * 1.15, s);
    stranger_put(world, "Ostrow", s + DVec3::X * 1.2, s);
    stranger_put(world, "Kit Fenn", DVec3::new(43.4, 0.0, 30.2), s);
    stranger_put(world, "Fenwick Marsh", DVec3::new(39.5, 0.0, 30.2), s);
    bd_carry(world, false, false);
    if let Some(me) = engine_script::quest_world::player(world)
        && let Some(mut t) = world.get_mut::<Transform>(me)
    {
        *t = Transform::from_translation(s + DVec3::Y * 1.08)
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
    }
    true
}

/// On their feet again: the stone talk goes on.
fn bd_unbumped(world: &mut World) -> bool {
    bd_put(world, &BD_AT_STONE, false, false)
}

fn bd_set_back(world: &mut World) -> bool {
    if !case_before(world) {
        bd_stone(world, true);
    }
    bd_at(world, &BD_AT_SET, false, true)
}

fn bd_hedge_down(world: &mut World) -> bool {
    bd_hedge(world, true);
    bd_put(world, &BD_AT_DOWN, false, false);
    case_mark(world)
}

fn bd_foot(world: &mut World) -> bool {
    bd_put(world, &BD_AT_FOOT, true, false);
    case_mark(world)
}

/// Whether the walk's talk at a station is open at its options.
fn bd_talk_open(world: &mut World) -> bool {
    if !law_options(world) {
        return false;
    }
    bd_quiet(world, true);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// The cross on the green from the north-east: the walk drawn up behind its bells, the
/// shrine beyond.
fn bd_cross_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(18.4, 2.8, 10.6), DVec3::new(12.8, 0.6, 15.0))
}

/// Under the oak from the south-west: the keeper reading, the walk round, the crown above.
fn bd_oak_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(31.4, 2.6, 20.6), DVec3::new(32.5, 2.0, 12.4))
}

fn bd_ow_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(36.4, 1.6, 19.2), DVec3::new(33.5, 0.75, 16.1))
}

/// At the barley's head: Fenwick Marsh by the stone, the thorn beyond, the player.
fn bd_stone_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(41.2, 3.0, 25.6), DVec3::new(40.9, 0.4, 30.9))
}

fn bd_bump_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(41.3, 2.3, 26.6), DVec3::new(41.3, 0.7, 31.1))
}

/// The thorn, the pale scar where the stone stood, the stone in the barley.
fn bd_crept_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(39.6, 3.0, 26.2), DVec3::new(39.7, 0.25, 31.2))
}

fn bd_set_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(42.6, 2.6, 26.4), DVec3::new(38.7, 0.5, 31.0))
}

/// Down the old way to the hedge across it, the common and the ford beyond.
fn bd_hedge_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(29.0, 3.2, 31.2), DVec3::new(24.0, 0.5, 38.6))
}

fn bd_reeve_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(19.0, 2.2, 33.0), DVec3::new(22.8, 0.7, 37.6))
}

fn bd_hedge_talk_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.6, 2.7, 35.4), DVec3::new(23.9, 0.6, 38.3))
}

fn bd_down_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.6, 3.0, 33.6), DVec3::new(24.0, 0.3, 39.2))
}

/// The ford meadow from above the Valley's walk: Halfbell's facing it, the stream behind them.
fn bd_ford_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(27.6, 3.4, 43.4), DVec3::new(23.4, 0.5, 49.0))
}

fn bd_ford_talk_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(28.4, 2.6, 49.6), DVec3::new(23.4, 0.7, 48.4))
}

/// From over the water: the two keepers either side of the stone, the crosses dipped.
fn bd_foot_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(27.6, 2.8, 53.2), DVec3::new(23.5, 0.6, 48.7))
}

/// Back at the cross: the bread and ale on the cloth by the shrine.
fn bd_home_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(14.6, 2.2, 13.6), DVec3::new(10.9, 0.5, 16.9))
}

/// The round's shots (`bounds`), and the same places before it (`bounds_before`).
pub fn bd_shots(dir: String, before: bool) -> ShotScript {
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
            sa_folk(world, editor);
            bd_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            sa_props_base(world);
            bd_props_base(world);
        }
    };
    let go = move |world: &mut World, ed: &mut Editor| {
        // The editor's markers off: the walk is ten people and as many markers.
        ed.icons = false;
        let hour = 10.0;
        let day = BD_DAY - 2;
        bd_sky(world, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: 132.0 - BD_DAY as f64,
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
        // Received a year ago into Imke Dunmore's household (SHOT-ONLY: R59's reception as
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
            "story.offices",
            "story.arms",
            "story.shrine_ale",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        // The dead and the barrow keep to their own rounds' shots; Hob Brisk's confession at
        // the grave (R69) stands, not yet set right (SHOT-ONLY).
        for q in ["story.revenant", "story.necromancer"] {
            let _ = call_api(world, q, json!({"act": "begin", "day": day as i64 + 60}));
        }
        if let Some(mut r) = world.get_resource_mut::<engine_script::revenant::Revenant>() {
            r.confessed_h = (day as f64 - 9.0) * 24.0 + 23.4;
            r.righted_h = -1.0;
        }
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        bd_api(
            world,
            json!({"act": "at", "stations": {
                "cross": at(BD_CROSS), "oak": at(BD_OAK), "long_stone": at(BD_STONE),
                "hedge": at(BD_HEDGE), "ford": at(BD_FORD), "home": at(BD_CROSS)}}),
        );
        fence_put_player(world, SA_AT_SHRINE, SA_SHRINE);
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
        bd_before_moments()
    } else {
        bd_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(12.6, 2.05, 13.4), DVec3::new(8.9, 1.0, 17.5)),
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

/// The walk's shots' moments (round 72).
fn bd_moments() -> Vec<LiveMoment> {
    vec![
        // Two days before: Mother Agnet by the shrine asks.
        sa_moment!("", |w| law_clock(w) > 3.0 && bd_morning(w), sa_shrine_view),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "About Rogation Monday", None))
                    || case_since(w) > 25.0
            },
            sa_shrine_view
        ),
        sa_moment!(
            "r72_00_about_rogation_monday",
            |w| case_options(w),
            sa_shrine_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "I'll walk with you.", None) || case_since(w) > 25.0,
            sa_shrine_view
        ),
        sa_moment!(
            "",
            |w| stranger_said(w, "Then be at", 16.0) && case_since(w) > 1.5,
            sa_shrine_view
        ),
        // Rogation Monday, eight: the walk drawn up at the cross.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && bd_station(w, 0),
            bd_cross_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "Bells first") && bd_at(w, &BD_AT_CROSS, false, true))
                    || case_since(w) > 40.0
            },
            bd_cross_view
        ),
        sa_moment!("r72_01_bells_first", |w| case_since(w) > 1.0, bd_cross_view),
        // Nine: the gospel under the oak, the boys switched.
        sa_moment!("", |w| case_since(w) > 2.0 && bd_station(w, 1), bd_oak_view),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "He causeth the grass") && bd_at(w, &BD_AT_OAK, false, true))
                    || case_since(w) > 40.0
            },
            bd_oak_view
        ),
        sa_moment!(
            "r72_02_the_gospel_under_the_oak",
            |w| case_since(w) > 1.0,
            bd_oak_view
        ),
        sa_moment!(
            "",
            |w| (sa_barked(w, "Ow! I'll remember it") && bd_ow(w)) || case_since(w) > 40.0,
            bd_ow_view
        ),
        sa_moment!("r72_03_ow", |w| case_since(w) > 0.6, bd_ow_view),
        // Ten: the long field's stone; the newcomer bumped, the stone found crept.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && bd_station(w, 2),
            bd_stone_view
        ),
        sa_moment!(
            "",
            |w| {
                (bd_talk_open(w) && bd_at(w, &BD_AT_STONE, false, false)) || case_since(w) > 40.0
            },
            bd_stone_view
        ),
        sa_moment!(
            "r72_04_a_new_face_on_the_stone",
            |w| case_options(w),
            bd_stone_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "Bump me, then.", None) || case_since(w) > 25.0,
            bd_bump_view
        ),
        sa_moment!(
            "r72_05_up_you_go",
            |w| stranger_said(w, "Ha! Up you go", 16.0) && bd_bumped(w) && case_since(w) > 1.2,
            bd_bump_view
        ),
        sa_moment!("", |w| bd_unbumped(w) && case_mark(w), bd_crept_view),
        sa_moment!(
            "r72_06_its_crept_nine_feet",
            |w| case_options(w),
            bd_crept_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "Hob Brisk moved it", None) || case_since(w) > 25.0,
            bd_crept_view
        ),
        sa_moment!(
            "",
            |w| (sa_barked(w, "Cursed be he") && bd_set_back(w)) || case_since(w) > 40.0,
            bd_set_view
        ),
        sa_moment!("r72_07_cursed_be_he", |w| case_since(w) > 1.0, bd_set_view),
        // Eleven: the new hedge across the old way.
        sa_moment!(
            "",
            |w| case_since(w) > 3.0 && bd_station(w, 3),
            bd_hedge_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "That hedge wasn't here") && bd_at(w, &BD_AT_HEDGE, false, true))
                    || case_since(w) > 40.0
            },
            bd_hedge_view
        ),
        sa_moment!(
            "r72_08_that_hedge_wasnt_here",
            |w| case_since(w) > 1.0,
            bd_hedge_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "That's Merrit Penn's") && bd_at(w, &BD_AT_HEDGE, false, false))
                    || case_since(w) > 40.0
            },
            bd_reeve_view
        ),
        sa_moment!("r72_09_leave_it", |w| case_since(w) > 1.0, bd_reeve_view),
        sa_moment!(
            "",
            |w| bd_talk_open(w) || case_since(w) > 40.0,
            bd_hedge_talk_view
        ),
        sa_moment!(
            "r72_10_throw_it_down",
            |w| case_options(w),
            bd_hedge_talk_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "The way's the way", None) || case_since(w) > 25.0,
            bd_hedge_talk_view
        ),
        sa_moment!(
            "",
            |w| (sa_barked(w, "Down it comes") && bd_hedge_down(w)) || case_since(w) > 40.0,
            bd_down_view
        ),
        sa_moment!(
            "r72_11_down_it_comes",
            |w| case_since(w) > 1.0,
            bd_down_view
        ),
        // Noon: Halfbell's walk on the ford meadow.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && bd_station(w, 4),
            bd_ford_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "This side of the water's") && bd_at(w, &BD_AT_FORD, false, true))
                    || case_since(w) > 40.0
            },
            bd_ford_view
        ),
        sa_moment!(
            "r72_12_two_walks_one_meadow",
            |w| case_since(w) > 1.0,
            bd_ford_view
        ),
        sa_moment!(
            "",
            |w| bd_talk_open(w) || case_since(w) > 40.0,
            bd_ford_talk_view
        ),
        sa_moment!(
            "r72_13_lower_the_cross",
            |w| case_options(w),
            bd_ford_talk_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "Lower the cross", Some(true)) || case_since(w) > 25.0,
            bd_ford_talk_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "A foot each on the stone, and one gospel") && bd_foot(w))
                    || case_since(w) > 40.0
            },
            bd_foot_view
        ),
        sa_moment!(
            "r72_14_a_foot_each_on_the_stone",
            |w| case_since(w) > 1.0,
            bd_foot_view
        ),
        // One: bread and ale at the cross.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && bd_station(w, 5),
            bd_home_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "Bread and ale") && bd_at(w, &BD_AT_HOME, false, true))
                    || case_since(w) > 40.0
            },
            bd_home_view
        ),
        sa_moment!(
            "r72_15_bread_and_ale",
            |w| case_since(w) > 1.0,
            bd_home_view
        ),
    ]
}

/// The same places and hours before this round.
fn bd_before_moments() -> Vec<LiveMoment> {
    vec![
        sa_moment!("", |w| law_clock(w) > 3.0 && bd_morning(w), sa_shrine_view),
        sa_moment!(
            "r72b_00_nothing_about_rogation",
            |w| standing_greeted(w) && case_since(w) > 3.0,
            sa_shrine_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 1.0 && bd_station(w, 0),
            bd_cross_view
        ),
        sa_moment!(
            "r72b_01_rogation_monday_at_eight",
            |w| case_since(w) > 10.0,
            bd_cross_view
        ),
        sa_moment!("", |w| case_since(w) > 1.0 && bd_station(w, 2), bd_set_view),
        sa_moment!(
            "r72b_02_the_stone_in_the_barley",
            |w| case_since(w) > 10.0,
            bd_set_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 1.0 && bd_station(w, 3),
            bd_hedge_view
        ),
        sa_moment!(
            "r72b_03_the_hedge_across_the_way",
            |w| case_since(w) > 10.0,
            bd_hedge_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 1.0 && bd_station(w, 4),
            bd_ford_view
        ),
        sa_moment!(
            "r72b_04_the_ford_at_noon",
            |w| case_since(w) > 10.0,
            bd_ford_view
        ),
    ]
}

// ----------------------------------------------------------------- round 73: the harvest

const HV_YARN: &str = "dialogue/shared/harvest.yarn";
/// The boon's day in the places files: Lammas week, 8 August, on the shots' calendar.
const HV_DAY: u64 = 140;
const HV_DAY_OF_YEAR: f64 = 220.0;
/// The reeve's acre (SHOT-ONLY): a broad strip of the long field east of R72's three, reaped
/// from the headland southward; the stretch its rows run over and how many ridges.
const HV_ACRE_X: (f64, f64) = (50.0, 61.0);
const HV_ACRE_Z: (f64, f64) = (30.6, 47.0);
const HV_ROWS_Z: (f64, f64) = (30.8, 46.8);
const HV_RIDGES: usize = 8;
/// The headland at the acre's head (the horn), the boon meal's cloth on the grass beside it,
/// the foot of Ostrow's strip and Ostrow's cart, the last handful, the stubble.
const HV_HEAD: DVec3 = DVec3::new(55.5, 0.0, 29.4);
const HV_CLOTH: DVec3 = DVec3::new(57.2, 0.0, 26.3);
const HV_TITHE: DVec3 = DVec3::new(41.4, 0.0, 29.4);
const HV_CART: DVec3 = DVec3::new(42.6, 0.0, 27.9);
const HV_NECK: DVec3 = DVec3::new(55.5, 0.0, 45.0);
const HV_STUBBLE: DVec3 = DVec3::new(55.5, 0.0, 37.5);
/// The hock-cart drawn up on the green short of the cross, its shafts to the west.
const HV_HOCK: DVec3 = DVec3::new(15.9, 0.0, 16.9);
/// Where the reeve asks, two days before, and the player before them.
const HV_REEVE_ASKS: DVec3 = DVec3::new(54.4, 0.0, 30.1);
const HV_AT_ASKS: DVec3 = DVec3::new(54.7, 0.6, 28.1);

/// The boon's hands (the spokesman first) and its binders.
const HV_HANDS: [&str; 7] = [
    "Garr Holm",
    "Corin Wainer",
    "Cobb Marsh",
    "Orm Saddler",
    "Tobb Lowe",
    "Harl Brand",
    "Ash Lowe",
];
const HV_BINDERS: [&str; 3] = ["Hesse Holm", "Mira Wainer", "Pell Wainer"];

/// The harvest's folk the yard has no body for yet (stand-in bodies).
const HV_FOLK: [(&str, &str, u32); 11] = [
    ("Lark Marsh", "hayward", 0x56603a),
    ("Rolf Brisk", "baker", 0x8a8070),
    ("Hob Marrow", "sexton", 0x3c3a40),
    ("Tobb Lowe", "field_hand", 0x6a5a40),
    ("Ash Lowe", "field_hand", 0x7a6446),
    ("Hesse Holm", "field_hand", 0x7e5446),
    ("Mira Wainer", "field_hand", 0x64485a),
    ("Old Bryn Penn", "elder", 0x6c685e),
    ("Pell Marrow", "field_hand", 0x76664a),
    ("Una Vell", "healer", 0x6a5a6a),
    ("Bee Lowe", "field_hand", 0x7a5a4a),
];

pub(super) fn hv_folk(world: &mut World, editor: &mut Editor) {
    for (i, (name, tag, hex)) in HV_FOLK.iter().enumerate() {
        if named_entity(world, name).is_some() {
            continue;
        }
        let feet = DVec3::new(170.0 + 2.0 * i as f64, 0.0, 100.0);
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

/// Ripe wheat, gold going to straw (a third darker than it reads: hex colours render bright).
fn hv_ripe(k: usize) -> StandardMaterial {
    let golds = [0x7c6a36, 0x84703a, 0x766432, 0x8a763e];
    StandardMaterial::hex(golds[k % golds.len()])
        .with_roughness(0.92)
        .with_detail(0.8, 0.03)
        .with_detail_in_world()
}

/// The wheat's stalks under the ears, darker.
fn hv_stalk(k: usize) -> StandardMaterial {
    let stalks = [0x665628, 0x6e5c2c, 0x5f5025, 0x72602f];
    StandardMaterial::hex(stalks[k % stalks.len()])
        .with_roughness(0.9)
        .with_detail(0.6, 0.02)
        .with_detail_in_world()
}

/// Bound straw: a sheaf's stalks.
fn hv_straw(k: usize) -> StandardMaterial {
    let straws = [0x8c7842, 0x84703e, 0x927e48];
    StandardMaterial::hex(straws[k % straws.len()])
        .with_roughness(0.85)
        .with_detail(0.45, 0.03)
}

/// A field's ripe corn (SHOT-ONLY) over `x` by `z` in `ridges` ridges, standing from `from`
/// to the field's end: each ridge a body of stalks under a softer band of ears, a fringe of
/// stalks along the face; pale stubble under all of it.
fn hv_corn(world: &mut World, name: &str, x: (f64, f64), z: (f64, f64), ridges: usize, from: f64) {
    let w = (x.1 - x.0) / ridges as f64;
    let stubble = StandardMaterial::hex(0x5e5232)
        .with_roughness(0.95)
        .with_detail(0.7, 0.03)
        .with_detail_in_world();
    let z0 = from.max(z.0);
    let len = z.1 - z0;
    for r in 0..ridges {
        let cx = x.0 + w * (r as f64 + 0.5);
        necro_part(
            world,
            &format!("{name} stubble {}", r + 1),
            DVec3::new(cx, 0.065, (z.0 + z.1) * 0.5),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::RoundedCuboid {
                size: [(w * 0.99) as f32, 0.05, (z.1 - z.0) as f32],
                radius: 0.01,
                segments: 0,
            },
            stubble,
        );
        if len < 0.1 {
            continue;
        }
        let h = 0.8 + ((r * 5) % 4) as f64 * 0.03;
        let mid = z0 + len * 0.5;
        necro_part(
            world,
            &format!("{name} barley {}", r + 1),
            DVec3::new(cx, 0.04 + (h - 0.12) * 0.5, mid),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::RoundedCuboid {
                size: [(w * 0.97) as f32, (h - 0.12) as f32, len as f32],
                radius: 0.03,
                segments: 0,
            },
            hv_stalk(r),
        );
        necro_part(
            world,
            &format!("{name} ears {}", r + 1),
            DVec3::new(cx, 0.04 + h - 0.09, mid),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::RoundedCuboid {
                size: [(w * 0.93) as f32, 0.18, (len - 0.04).max(0.05) as f32],
                radius: 0.08,
                segments: 0,
            },
            hv_ripe(r),
        );
        // A fringe of stalks along the face, a little ragged.
        for k in 0..5 {
            let fx = cx + w * (k as f64 - 2.0) * 0.18;
            let lean = ((r * 7 + k * 3) % 5) as f64 * 0.025;
            let base = DVec3::new(fx, 0.08, z0 + 0.02);
            let top = DVec3::new(
                fx + lean - 0.05,
                0.04 + h + 0.02 + (k % 3) as f64 * 0.03,
                z0 - 0.05 - lean,
            );
            sa_rod(
                world,
                &format!("{name} fringe {}-{k}", r + 1),
                base,
                top,
                0.012,
                hv_stalk(r + k),
            );
            let d = (top - base).normalize();
            necro_part(
                world,
                &format!("{name} fringe ear {}-{k}", r + 1),
                top + d * 0.04,
                Quat::from_rotation_arc(Vec3::Y, d.as_vec3()),
                Vec3::new(1.0, 2.2, 1.0),
                Shape::Sphere {
                    radius: 0.03,
                    segments: 0,
                },
                hv_ripe(r + k),
            );
        }
    }
}

/// A sheaf (SHOT-ONLY) from its butt at `base` to its ears at `top`, bound at the middle.
fn hv_sheaf(world: &mut World, name: &str, base: DVec3, top: DVec3, k: usize) {
    let d = (top - base).normalize();
    sa_rod(
        world,
        &format!("{name} stalks"),
        base,
        top,
        0.1,
        hv_straw(k),
    );
    necro_part(
        world,
        &format!("{name} ears"),
        top + d * 0.04,
        Quat::from_rotation_arc(Vec3::Y, d.as_vec3()),
        Vec3::new(1.0, 1.3, 1.0),
        Shape::Sphere {
            radius: 0.12,
            segments: 0,
        },
        hv_ripe(k + 1),
    );
    let band = base + (top - base) * 0.55;
    sa_rod(
        world,
        &format!("{name} band"),
        band - d * 0.025,
        band + d * 0.025,
        0.108,
        StandardMaterial::hex(0x5e4e2a).with_roughness(0.9),
    );
}

/// A green bough (SHOT-ONLY) stuck in at `at`: the shrine's tenth.
fn hv_bough(world: &mut World, name: &str, at: DVec3) {
    sa_rod(
        world,
        &format!("{name} twig"),
        at - DVec3::Y * 0.15,
        at + DVec3::new(0.05, 0.28, 0.02),
        0.012,
        StandardMaterial::hex(0x4a3a26),
    );
    for (i, (dx, dy, dz, r)) in [
        (0.0, 0.27, 0.0, 0.11),
        (0.09, 0.19, 0.05, 0.09),
        (-0.08, 0.16, -0.04, 0.09),
        (0.03, 0.1, -0.09, 0.08),
    ]
    .into_iter()
    .enumerate()
    {
        necro_part(
            world,
            &format!("{name} leaves {i}"),
            at + DVec3::new(dx, dy, dz),
            Quat::from_rotation_y(i as f32),
            Vec3::new(1.0, 0.8, 1.0),
            Shape::Sphere {
                radius: r,
                segments: 0,
            },
            sa_leaf(i),
        );
    }
}

/// A stook (SHOT-ONLY): six sheaves leant together ears up, a green bough in its top if it
/// holds the shrine's sheaf.
fn hv_stook(world: &mut World, name: &str, at: DVec3, turn: f64, bough: bool) {
    for i in 0..6 {
        let a = turn + i as f64 * std::f64::consts::TAU / 6.0;
        let out = DVec3::new(a.cos(), 0.0, a.sin());
        hv_sheaf(
            world,
            &format!("{name} sheaf {i}"),
            at + out * 0.3 + DVec3::Y * 0.04,
            at + out * 0.08 + DVec3::Y * 0.78,
            i,
        );
    }
    if bough {
        hv_bough(world, &format!("{name} bough"), at + DVec3::Y * 0.82);
    }
}

/// A two-wheeled harvest cart (SHOT-ONLY) at `at`, its shafts toward `turn` (0 = north) and
/// resting on the ground, loaded `layers` deep with sheaves laid crosswise, ears inward.
/// Returns the cart's forward and right.
fn hv_cart(world: &mut World, name: &str, at: DVec3, turn: f32, layers: usize) -> (DVec3, DVec3) {
    use engine::render::MaterialPreset;
    let wood = StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world();
    let dark = StandardMaterial::hex(0x4a3824).with_roughness(0.8);
    let rot = Quat::from_rotation_y(turn);
    let f = (rot * Vec3::NEG_Z).as_dvec3();
    let r = (rot * Vec3::X).as_dvec3();
    let bed = 0.95;
    necro_part(
        world,
        &format!("{name} bed"),
        at + DVec3::Y * bed,
        rot,
        Vec3::ONE,
        Shape::Cuboid {
            size: [1.3, 0.08, 2.5],
        },
        wood,
    );
    let axle = rot * Vec3::X;
    for (s, side) in [(-1.0, "left"), (1.0, "right")] {
        for (k, y) in [0.28, 0.55].into_iter().enumerate() {
            necro_part(
                world,
                &format!("{name} rail {side} {k}"),
                at + r * (0.66 * s) + DVec3::Y * (bed + y),
                rot,
                Vec3::ONE,
                Shape::Cuboid {
                    size: [0.05, 0.06, 2.6],
                },
                wood,
            );
        }
        for k in 0..5 {
            let p = at + r * (0.66 * s) + f * (-1.1 + 0.55 * k as f64);
            sa_rod(
                world,
                &format!("{name} stave {side} {k}"),
                p + DVec3::Y * bed,
                p + DVec3::Y * (bed + 0.6),
                0.025,
                wood,
            );
        }
        let hub = at + r * (0.84 * s) + DVec3::Y * 0.62;
        necro_part(
            world,
            &format!("{name} wheel {side}"),
            hub,
            Quat::from_rotation_arc(Vec3::Y, axle),
            Vec3::ONE,
            Shape::Torus {
                radius: 0.58,
                tube: 0.045,
                segments: 32,
            },
            dark,
        );
        necro_part(
            world,
            &format!("{name} hub {side}"),
            hub,
            Quat::from_rotation_arc(Vec3::Y, axle),
            Vec3::ONE,
            Shape::Cylinder {
                radius: 0.09,
                height: 0.22,
                segments: 0,
            },
            dark,
        );
        for k in 0..8 {
            let a = k as f64 * std::f64::consts::TAU / 8.0;
            let rim = hub + (f * a.cos() + DVec3::Y * a.sin()) * 0.56;
            sa_rod(
                world,
                &format!("{name} spoke {side} {k}"),
                hub,
                rim,
                0.02,
                dark,
            );
        }
        sa_rod(
            world,
            &format!("{name} shaft {side}"),
            at + r * (0.48 * s) + f * 1.2 + DVec3::Y * (bed - 0.02),
            at + r * (0.42 * s) + f * 3.3 + DVec3::Y * 0.12,
            0.035,
            wood,
        );
    }
    sa_rod(
        world,
        &format!("{name} axle"),
        at - r * 0.84 + DVec3::Y * 0.62,
        at + r * 0.84 + DVec3::Y * 0.62,
        0.04,
        dark,
    );
    for layer in 0..layers {
        let y = bed + 0.12 + layer as f64 * 0.2;
        // Built out over the rails, then drawn in to a ridge.
        let out = match layer {
            0..=2 => 0.72 + 0.05 * layer as f64,
            3 => 0.7,
            _ => 0.55,
        };
        let rows = if layer >= 4 { 7 } else { 9 };
        for k in 0..rows {
            let along = (k as f64 - (rows - 1) as f64 * 0.5) * 0.28;
            for s in [-1.0, 1.0] {
                let side = if s < 0.0 { "l" } else { "r" };
                hv_sheaf(
                    world,
                    &format!("{name} load {layer} {k} {side}"),
                    at + f * along + r * (out * s) + DVec3::Y * y,
                    at + f * along + r * (0.06 * s) + DVec3::Y * (y + 0.03),
                    k + layer,
                );
            }
        }
    }
    (f, r)
}

/// The last handful left standing (SHOT-ONLY), a few stalks with their ears.
fn hv_handful(world: &mut World) {
    let c = HV_NECK;
    for i in 0..14 {
        let a = i as f64 * 2.4;
        let r = 0.03 + (i % 4) as f64 * 0.035;
        let (dx, dz) = (a.cos() * r, a.sin() * r);
        let base = c + DVec3::new(dx, 0.08, dz);
        let top = c + DVec3::new(dx * 1.8, 0.88 + (i % 3) as f64 * 0.05, dz * 1.8);
        sa_rod(
            world,
            &format!("Hv acre handful {i}"),
            base,
            top,
            0.022,
            hv_straw(i),
        );
        let d = (top - base).normalize();
        necro_part(
            world,
            &format!("Hv acre handful ear {i}"),
            top + d * 0.06,
            Quat::from_rotation_arc(Vec3::Y, d.as_vec3()),
            Vec3::new(1.0, 2.2, 1.0),
            Shape::Sphere {
                radius: 0.045,
                segments: 0,
            },
            hv_ripe(i),
        );
    }
}

/// The acre's ground and the long field's other strips (SHOT-ONLY), the corn ripe: R72's
/// young barley taken up, the headland run on along the acre, the merestone back by the thorn
/// (R72's walk as done).
pub(super) fn hv_props_base(world: &mut World) {
    use engine::render::MaterialPreset;
    if named_entity(world, "Hv land acre bed").is_some() {
        return;
    }
    let soil = StandardMaterial::preset(MaterialPreset::ForestSoil).with_triplanar_world();
    arms_despawn(world, "Bd land barley");
    bd_ground(world, "Hv land acre bed", HV_ACRE_X, HV_ACRE_Z, 0.04, soil);
    bd_ground(
        world,
        "Hv land headland",
        (HV_ACRE_X.0, HV_ACRE_X.1 + 1.0),
        (28.4, 30.4),
        0.036,
        soil,
    );
    hv_corn(
        world,
        "Hv land strip 1",
        BD_STRIPS[0],
        (31.0, 46.6),
        5,
        31.0,
    );
    bd_stone(world, true);
}

/// A view of the harvest's state, as the field shows it.
struct HvSeen {
    cut: f64,
    neck: String,
    ended: bool,
    next: usize,
    tithe: String,
    meal: String,
}

fn hv_seen(world: &mut World) -> HvSeen {
    let s = if case_before(world) {
        Value::Null
    } else {
        hv_api(world, json!({}))
    };
    let text = |k: &str| s[k].as_str().unwrap_or_default().to_string();
    HvSeen {
        cut: s["cut"].as_f64().unwrap_or(0.0),
        neck: text("neck"),
        ended: s["ended"].as_bool().unwrap_or(false),
        next: s["next"].as_u64().unwrap_or(0) as usize,
        tithe: text("tithe"),
        meal: text("meal"),
    }
}

/// How far south the reaping has come.
fn hv_front(cut: f64) -> f64 {
    HV_ROWS_Z.0 + cut * (HV_ROWS_Z.1 - HV_ROWS_Z.0)
}

/// The fields as the harvest stands (SHOT-ONLY), redrawn when it changes: the acre standing
/// south of the reaping's front, stubble and stooks behind it (carted once the harvest's
/// home), the last handful till it's cut; the strips reaped earlier in the week stooked, the
/// shrine's sheaves boughed; Ostrow's cart on the headland in the afternoon, the boughed
/// sheaves in it till they're set out; the boon meal at noon; the hock-cart and the supper on
/// the green. Before this round nobody reaps: the corn stands everywhere.
fn hv_field(world: &mut World) {
    static KEY: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let before = case_before(world);
    let s = hv_seen(world);
    let key = format!(
        "{before} {} {} {} {} {} {}",
        (s.cut * 40.0).floor(),
        s.neck,
        s.ended,
        s.next,
        s.tithe,
        s.meal
    );
    {
        let Ok(mut k) = KEY.lock() else {
            return;
        };
        if *k == key {
            return;
        }
        *k = key;
    }
    arms_despawn(world, "Hv acre");
    let front = if before { HV_ROWS_Z.0 } else { hv_front(s.cut) };
    hv_corn(world, "Hv acre", HV_ACRE_X, HV_ROWS_Z, HV_RIDGES, front);
    if !before && s.cut >= 0.999 && s.neck.is_empty() {
        hv_handful(world);
    }
    if !before && !s.ended {
        for (k, z) in [32.0, 34.5, 37.0, 39.5, 42.0, 44.5].into_iter().enumerate() {
            if z + 1.2 >= front {
                continue;
            }
            for (i, x) in [51.4, 54.1, 56.9, 59.6].into_iter().enumerate() {
                let at = DVec3::new(x, 0.0, z);
                if DVec3::new(x - HV_NECK.x, 0.0, z - HV_NECK.z).length() < 2.8 {
                    continue;
                }
                hv_stook(
                    world,
                    &format!("Hv acre stook {k}{i}"),
                    at,
                    (k * 4 + i) as f64 * 0.7,
                    (k + i) % 3 == 1,
                );
            }
        }
    }
    // The strips reaped earlier in the week, Ostrow's (2) and the next (3).
    for (n, strip) in [(2, BD_STRIPS[1]), (3, BD_STRIPS[2])] {
        let name = format!("Hv acre strip {n}");
        if before {
            hv_corn(world, &name, strip, (31.0, 46.6), 5, 31.0);
            continue;
        }
        hv_corn(world, &name, strip, (31.0, 46.6), 5, 46.6);
        let w = strip.1 - strip.0;
        for (k, z) in [32.4, 34.9, 37.4, 39.9, 42.4, 44.9].into_iter().enumerate() {
            for (i, x) in [strip.0 + w * 0.25, strip.0 + w * 0.75]
                .into_iter()
                .enumerate()
            {
                hv_stook(
                    world,
                    &format!("{name} stook {k}{i}"),
                    DVec3::new(x, 0.0, z),
                    (k * 2 + i + n) as f64 * 0.9,
                    (k + i + n) % 3 == 0,
                );
            }
        }
    }
    if before {
        return;
    }
    // Ostrow's cart, from the tithe till the neck.
    if s.next == 3 {
        let set_out = s.tithe == "set_out" || s.tithe == "told";
        let (f, r) = hv_cart(
            world,
            "Hv acre cart",
            HV_CART,
            std::f32::consts::FRAC_PI_2,
            2,
        );
        let top = HV_CART + DVec3::Y * (0.95 + 0.12 + 2.0 * 0.2 + 0.02);
        if set_out {
            for i in 0..4 {
                let at = DVec3::new(41.7 + 0.62 * i as f64, 0.0, 31.0);
                hv_sheaf(
                    world,
                    &format!("Hv acre set out {i}"),
                    at + DVec3::Y * 0.04,
                    at + DVec3::Y * 0.86,
                    i,
                );
                hv_bough(
                    world,
                    &format!("Hv acre set out bough {i}"),
                    at + DVec3::Y * 0.9,
                );
            }
        } else {
            for (i, (along, side)) in [(-0.85, 0.5), (-0.25, -0.45), (0.35, 0.55), (0.9, -0.5)]
                .into_iter()
                .enumerate()
            {
                hv_bough(
                    world,
                    &format!("Hv acre cart bough {i}"),
                    top + f * along + r * side,
                );
            }
        }
    }
    // The boon meal on its cloth, from noon till the tithe; the rest of the bread once the
    // custumal's read.
    if s.next == 2 {
        hv_meal(world);
    }
    // The hock-cart and the harvest supper on the green.
    if s.next >= 4 {
        hv_hock(world);
    }
}

/// The boon meal (SHOT-ONLY): a cloth on the grass by the headland, too few loaves, a cheese,
/// the ale.
fn hv_meal(world: &mut World) {
    use engine::render::MaterialPreset;
    let c = HV_CLOTH;
    necro_part(
        world,
        "Hv acre meal cloth",
        c + DVec3::Y * 0.035,
        Quat::from_rotation_y(0.1),
        Vec3::ONE,
        Shape::Cuboid {
            size: [1.5, 0.01, 0.95],
        },
        StandardMaterial::hex(0xe6dfcc).with_roughness(0.95),
    );
    let bread = StandardMaterial::hex(0x9a6a34).with_roughness(0.8);
    for (i, (dx, dz)) in [(-0.45, -0.18), (0.1, 0.2)].into_iter().enumerate() {
        necro_part(
            world,
            &format!("Hv acre meal loaf {i}"),
            c + DVec3::new(dx, 0.085, dz),
            Quat::from_rotation_y(i as f32),
            Vec3::new(1.3, 0.62, 1.0),
            Shape::Sphere {
                radius: 0.09,
                segments: 0,
            },
            bread,
        );
    }
    necro_part(
        world,
        "Hv acre meal cheese",
        c + DVec3::new(-0.12, 0.075, -0.05),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cylinder {
            radius: 0.11,
            height: 0.07,
            segments: 0,
        },
        StandardMaterial::hex(0xc8b064).with_roughness(0.7),
    );
    let pot = StandardMaterial::hex(0x8a5a3a).with_roughness(0.7);
    for (i, (dx, dz, r, h)) in [
        (0.62, -0.3, 0.07, 0.24),
        (-0.62, -0.32, 0.03, 0.07),
        (0.0, -0.36, 0.03, 0.07),
        (-0.3, 0.36, 0.03, 0.07),
    ]
    .into_iter()
    .enumerate()
    {
        necro_part(
            world,
            &format!("Hv acre meal pot {i}"),
            c + DVec3::new(dx, 0.035 + h * 0.5, dz),
            Quat::IDENTITY,
            Vec3::ONE,
            Shape::Cylinder {
                radius: r,
                height: h as f32,
                segments: 0,
            },
            pot,
        );
    }
    necro_part(
        world,
        "Hv acre meal cask",
        c + DVec3::new(1.15, 0.27, -0.1),
        Quat::IDENTITY,
        Vec3::ONE,
        Shape::Cylinder {
            radius: 0.22,
            height: 0.5,
            segments: 0,
        },
        StandardMaterial::preset(MaterialPreset::WoodPlanks).with_triplanar_world(),
    );
}

/// The hock-cart (SHOT-ONLY) on the green: the last load piled high, crowned with green
/// boughs, the neck on top; the harvest supper laid by the cross.
fn hv_hock(world: &mut World) {
    let (f, r) = hv_cart(
        world,
        "Hv acre hock",
        HV_HOCK,
        std::f32::consts::FRAC_PI_2,
        6,
    );
    let top = HV_HOCK + DVec3::Y * (0.95 + 0.12 + 6.0 * 0.2);
    for k in 0..7 {
        let along = (k as f64 - 3.0) * 0.36;
        let side = if k % 2 == 0 { 0.22 } else { -0.22 };
        hv_bough(
            world,
            &format!("Hv acre hock bough {k}"),
            top + f * along + r * side,
        );
    }
    // The neck: the last handful plaited, tied with a red ribbon, set up on the load.
    let neck = top + DVec3::Y * 0.2;
    sa_rod(
        world,
        "Hv acre hock neck stalks",
        neck,
        neck + DVec3::Y * 0.55,
        0.035,
        hv_straw(1),
    );
    necro_part(
        world,
        "Hv acre hock neck ears",
        neck + DVec3::Y * 0.66,
        Quat::IDENTITY,
        Vec3::new(1.0, 2.0, 1.0),
        Shape::Sphere {
            radius: 0.08,
            segments: 0,
        },
        hv_ripe(2),
    );
    sa_rod(
        world,
        "Hv acre hock neck ribbon",
        neck + DVec3::Y * 0.3,
        neck + DVec3::Y * 0.36,
        0.045,
        StandardMaterial::hex(0x8e2222).with_roughness(0.7),
    );
    bd_feast(world);
    necro_part(
        world,
        "Hv acre supper beef",
        BD_CLOTH + DVec3::new(-0.18, 0.1, 0.28),
        Quat::from_rotation_y(0.4),
        Vec3::ONE,
        Shape::RoundedCuboid {
            size: [0.34, 0.16, 0.24],
            radius: 0.06,
            segments: 0,
        },
        StandardMaterial::hex(0x5e3420).with_roughness(0.6),
    );
}

/// Where `who` stands and how they're turned (none when parked off-shot); "you" the player.
fn hv_body(world: &mut World, who: &str) -> Option<(DVec3, Quat)> {
    let e = if who == "you" {
        engine_script::quest_world::player(world)?
    } else {
        named_entity(world, who)?
    };
    let t = world.get::<Transform>(e)?;
    if t.translation.y < -100.0 {
        return None;
    }
    let feet = if who == "you" {
        t.translation - DVec3::Y * 0.6
    } else {
        t.translation
    };
    Some((feet, t.rotation))
}

/// A sickle (SHOT-ONLY) in the right hand of someone at `feet` turned `rot`: low and
/// forward as they reap, or raised high (`up`) for the neck.
fn hv_sickle(world: &mut World, name: &str, feet: DVec3, rot: Quat, up: bool) {
    let steel = StandardMaterial::hex(0x7d8186)
        .with_metallic(0.8)
        .with_roughness(0.35);
    let wood = StandardMaterial::hex(0x5a4028).with_roughness(0.8);
    let w = |v: Vec3| feet + (rot * v).as_dvec3();
    let (hand, a, b) = if up {
        (Vec3::new(0.33, 1.55, -0.05), Vec3::Y, Vec3::NEG_X)
    } else {
        (Vec3::new(0.36, 0.9, -0.26), Vec3::NEG_Z, Vec3::NEG_X)
    };
    let end = hand + a * 0.14;
    sa_rod(
        world,
        &format!("{name} handle"),
        w(hand - a * 0.04),
        w(end),
        0.022,
        wood,
    );
    // The blade: a crescent from the handle's end, out and round toward the hand.
    let n = a.cross(b);
    let c = end + a * 0.07 + b * 0.18;
    let v0 = (end - c).normalize() * 0.19;
    let mut prev = end;
    for k in 1..=6 {
        let p = c + Quat::from_axis_angle(n, k as f32 / 6.0 * 3.3) * v0;
        sa_rod(
            world,
            &format!("{name} blade {k}"),
            w(prev),
            w(p),
            0.017 - k as f32 * 0.0017,
            steel,
        );
        prev = p;
    }
}

/// The tools of the day in their hands (SHOT-ONLY): sickles, the hayward's horn, the
/// custumal, the gleaning bell, the baker's basket, the neck held up.
fn hv_carry(world: &mut World, carry: &[(&str, &str)], line: bool) {
    arms_despawn(world, "Hv hand");
    if case_before(world) {
        return;
    }
    let mut all: Vec<(&str, &str)> = carry.to_vec();
    if line {
        all.extend(HV_HANDS.iter().map(|h| (*h, "sickle")));
    }
    for (who, what) in all {
        let Some((feet, rot)) = hv_body(world, who) else {
            continue;
        };
        let name = format!("Hv hand {who} {what}");
        let w = |v: Vec3| feet + (rot * v).as_dvec3();
        match what {
            "sickle" | "sickle up" => hv_sickle(world, &name, feet, rot, what == "sickle up"),
            "horn" => {
                // An ox horn at the mouth, its bell up and out.
                let mouth = Vec3::new(0.06, 1.02, -0.3);
                let d = rot * Vec3::new(-0.7, 0.6, -0.45).normalize();
                necro_part(
                    world,
                    &name,
                    w(mouth) + d.as_dvec3() * 0.27,
                    Quat::from_rotation_arc(Vec3::Y, -d),
                    Vec3::ONE,
                    Shape::Cone {
                        radius: 0.1,
                        height: 0.55,
                        segments: 0,
                    },
                    StandardMaterial::hex(0x8a7a5c).with_roughness(0.5),
                );
            }
            "book" => {
                // Held open before them, its two leaves in a shallow V, tipped to be read.
                for (k, s) in [(0, -1.0f32), (1, 1.0)] {
                    let leaf = rot * Quat::from_rotation_x(0.6) * Quat::from_rotation_z(s * 0.22);
                    let at = w(Vec3::new(s * 0.11, 1.02, -0.42));
                    necro_part(
                        world,
                        &format!("{name} board {k}"),
                        at - DVec3::Y * 0.012,
                        leaf,
                        Vec3::ONE,
                        Shape::Cuboid {
                            size: [0.22, 0.014, 0.3],
                        },
                        StandardMaterial::hex(0x4a2e1e).with_roughness(0.7),
                    );
                    necro_part(
                        world,
                        &format!("{name} leaf {k}"),
                        at,
                        leaf,
                        Vec3::ONE,
                        Shape::Cuboid {
                            size: [0.2, 0.012, 0.28],
                        },
                        StandardMaterial::hex(0xb8ad94).with_roughness(0.9),
                    );
                }
            }
            "bread" => {
                // The rest of the loaves on the cloth, and a second cheese.
                let c = HV_CLOTH;
                for (i, (dx, dz)) in [(-0.15, 0.22), (0.38, -0.22), (0.55, 0.12), (-0.5, 0.2)]
                    .into_iter()
                    .enumerate()
                {
                    necro_part(
                        world,
                        &format!("{name} loaf {i}"),
                        c + DVec3::new(dx, 0.085, dz),
                        Quat::from_rotation_y(i as f32 + 2.0),
                        Vec3::new(1.3, 0.62, 1.0),
                        Shape::Sphere {
                            radius: 0.09,
                            segments: 0,
                        },
                        StandardMaterial::hex(0x9a6a34).with_roughness(0.8),
                    );
                }
                necro_part(
                    world,
                    &format!("{name} cheese"),
                    c + DVec3::new(0.3, 0.075, -0.02),
                    Quat::IDENTITY,
                    Vec3::ONE,
                    Shape::Cylinder {
                        radius: 0.11,
                        height: 0.07,
                        segments: 0,
                    },
                    StandardMaterial::hex(0xc8b064).with_roughness(0.7),
                );
            }
            "bell" => {
                // Rung at the shoulder, clear of the body (the stand-ins are 1.2 m capsules:
                // anything held higher floats over their heads).
                let hand = w(Vec3::new(0.44, 0.92, -0.1));
                sa_rod(
                    world,
                    &format!("{name} handle"),
                    hand,
                    hand + DVec3::Y * 0.22,
                    0.028,
                    StandardMaterial::hex(0x4a3824),
                );
                necro_part(
                    world,
                    &format!("{name} cup"),
                    hand - DVec3::Y * 0.1,
                    Quat::IDENTITY,
                    Vec3::ONE,
                    Shape::Cone {
                        radius: 0.13,
                        height: 0.22,
                        segments: 0,
                    },
                    StandardMaterial::hex(0xa07c34)
                        .with_metallic(0.8)
                        .with_roughness(0.35),
                );
            }
            "basket" => {
                let at = w(Vec3::new(0.0, 0.85, -0.38));
                necro_part(
                    world,
                    &format!("{name} wicker"),
                    at,
                    Quat::IDENTITY,
                    Vec3::ONE,
                    Shape::Cylinder {
                        radius: 0.22,
                        height: 0.18,
                        segments: 0,
                    },
                    StandardMaterial::hex(0x6a5030).with_roughness(0.9),
                );
                for (i, (dx, dz)) in [(-0.08, -0.05), (0.08, 0.04), (0.0, 0.1)]
                    .into_iter()
                    .enumerate()
                {
                    necro_part(
                        world,
                        &format!("{name} loaf {i}"),
                        at + DVec3::new(dx, 0.11, dz),
                        Quat::from_rotation_y(i as f32),
                        Vec3::new(1.3, 0.62, 1.0),
                        Shape::Sphere {
                            radius: 0.085,
                            segments: 0,
                        },
                        StandardMaterial::hex(0x9a6a34).with_roughness(0.8),
                    );
                }
            }
            "neck" => {
                // Held up from the shoulder, the ears over the head.
                let hand = w(Vec3::new(0.32, 1.62, -0.05));
                sa_rod(
                    world,
                    &format!("{name} stalks"),
                    hand - DVec3::Y * 0.12,
                    hand + DVec3::Y * 0.42,
                    0.035,
                    hv_straw(0),
                );
                necro_part(
                    world,
                    &format!("{name} ears"),
                    hand + DVec3::Y * 0.52,
                    Quat::IDENTITY,
                    Vec3::new(1.0, 2.0, 1.0),
                    Shape::Sphere {
                        radius: 0.08,
                        segments: 0,
                    },
                    hv_ripe(1),
                );
            }
            _ => {}
        }
    }
}

/// `who` bent over by `a` radians (after they're put).
fn hv_bend(world: &mut World, who: &str, a: f32) {
    if let Some(e) = named_entity(world, who)
        && let Some(mut t) = world.get_mut::<Transform>(e)
        && t.translation.y > -100.0
    {
        t.rotation *= Quat::from_rotation_x(-a);
    }
}

/// The hands in their line at the reaping's front, bent to the corn (the player among them
/// when `me`), the binders behind them tying sheaves.
fn hv_line(world: &mut World, me: bool) {
    let z = hv_front(hv_seen(world).cut);
    let slots = if me { 8 } else { 7 };
    let x0 = HV_ACRE_X.0 + 0.9;
    let dx = (HV_ACRE_X.1 - HV_ACRE_X.0 - 1.8) / (slots - 1) as f64;
    let mut k = 0;
    for i in 0..slots {
        let at = DVec3::new(x0 + dx * i as f64, 0.0, z - 0.45);
        if me && i == 5 {
            fence_put_player(world, at + DVec3::Y * 0.6, at + DVec3::new(0.0, 0.6, 3.0));
            continue;
        }
        let who = HV_HANDS[k];
        k += 1;
        stranger_put(world, who, at, at + DVec3::Z * 3.0);
        hv_bend(world, who, 0.45 + (i % 3) as f32 * 0.09);
    }
    for (i, who) in HV_BINDERS.iter().enumerate() {
        let at = DVec3::new(HV_ACRE_X.0 + 2.2 + 3.3 * i as f64, 0.0, z - 2.0);
        stranger_put(world, who, at, at + DVec3::new(0.6, 0.0, 1.0));
        // A capsule tips at its feet: past a third of a radian it reads as fallen, not stooped.
        hv_bend(world, who, 0.3);
    }
}

/// Where the harvest stands at a moment (SHOT-ONLY: their walks between skipped): the folk,
/// what they face, who's bent and what's in hand, the player.
struct HvSpot {
    folk: &'static [(&'static str, DVec3)],
    extra: &'static [(&'static str, DVec3)],
    face: DVec3,
    turned: &'static [(&'static str, DVec3)],
    bent: &'static [(&'static str, f32)],
    carry: &'static [(&'static str, &'static str)],
    me: DVec3,
    me_face: DVec3,
    /// The hands reaping in their line at the front (the player among them when `me_in_line`).
    line: bool,
    me_in_line: bool,
}

const HV_SICKLES: &[(&str, &str)] = &[
    ("Garr Holm", "sickle"),
    ("Corin Wainer", "sickle"),
    ("Cobb Marsh", "sickle"),
    ("Orm Saddler", "sickle"),
    ("Tobb Lowe", "sickle"),
    ("Harl Brand", "sickle"),
    ("Ash Lowe", "sickle"),
];

/// Six in the morning: the hayward at the wheat's edge with the horn, the reeve by them,
/// the boon's hands drawn up on the headland.
const HV_AT_HORN: HvSpot = HvSpot {
    folk: &[
        ("Lark Marsh", DVec3::new(55.0, 0.0, 30.4)),
        ("Aldous Penn", DVec3::new(56.6, 0.0, 30.6)),
        ("Garr Holm", DVec3::new(53.0, 0.0, 28.5)),
        ("Corin Wainer", DVec3::new(54.2, 0.0, 28.1)),
        ("Cobb Marsh", DVec3::new(55.5, 0.0, 27.9)),
        ("Orm Saddler", DVec3::new(56.8, 0.0, 28.2)),
        ("Tobb Lowe", DVec3::new(58.0, 0.0, 28.7)),
        ("Harl Brand", DVec3::new(53.6, 0.0, 27.0)),
        ("Ash Lowe", DVec3::new(57.4, 0.0, 26.9)),
        ("Hesse Holm", DVec3::new(52.4, 0.0, 27.4)),
        ("Mira Wainer", DVec3::new(58.8, 0.0, 27.4)),
        ("Pell Wainer", DVec3::new(59.4, 0.0, 28.4)),
        ("Fenwick Marsh", DVec3::new(55.0, 0.0, 26.5)),
    ],
    extra: &[],
    face: DVec3::new(55.0, 0.0, 30.4),
    turned: &[
        ("Lark Marsh", DVec3::new(55.5, 0.0, 27.0)),
        ("Aldous Penn", DVec3::new(55.5, 0.0, 27.0)),
    ],
    bent: &[],
    carry: &[
        ("Lark Marsh", "horn"),
        ("Garr Holm", "sickle"),
        ("Corin Wainer", "sickle"),
        ("Cobb Marsh", "sickle"),
        ("Orm Saddler", "sickle"),
        ("Tobb Lowe", "sickle"),
        ("Harl Brand", "sickle"),
        ("Ash Lowe", "sickle"),
    ],
    me: DVec3::new(56.3, 0.6, 27.3),
    me_face: DVec3::new(55.0, 0.6, 30.4),
    line: false,
    me_in_line: false,
};

/// Mid-morning: the line across the acre, the reeve and the hayward on the headland watching,
/// Fenwick Marsh among the first stooks.
const HV_AT_LINE: HvSpot = HvSpot {
    folk: &[
        ("Aldous Penn", DVec3::new(53.4, 0.0, 29.7)),
        ("Lark Marsh", DVec3::new(58.2, 0.0, 29.9)),
        ("Fenwick Marsh", DVec3::new(60.3, 0.0, 31.6)),
    ],
    extra: &[],
    face: DVec3::new(55.5, 0.0, 36.0),
    turned: &[],
    bent: &[],
    carry: &[],
    me: HV_AT_ASKS,
    me_face: HV_HEAD,
    line: true,
    me_in_line: true,
};

/// Noon: the boon round its cloth by the headland.
const HV_MEAL_FOLK: &[(&str, DVec3)] = &[
    ("Garr Holm", DVec3::new(58.65, 0.0, 26.3)),
    ("Cobb Marsh", DVec3::new(58.31, 0.0, 25.56)),
    ("Mother Agnet", DVec3::new(57.2, 0.0, 25.15)),
    ("Corin Wainer", DVec3::new(56.09, 0.0, 25.56)),
    ("Aldous Penn", DVec3::new(55.75, 0.0, 26.3)),
    ("Orm Saddler", DVec3::new(56.09, 0.0, 27.04)),
    ("Tobb Lowe", DVec3::new(58.31, 0.0, 27.04)),
    ("Harl Brand", DVec3::new(55.0, 0.0, 24.8)),
    ("Ash Lowe", DVec3::new(56.2, 0.0, 24.1)),
    ("Hesse Holm", DVec3::new(57.8, 0.0, 23.9)),
    ("Mira Wainer", DVec3::new(59.0, 0.0, 24.4)),
    ("Pell Wainer", DVec3::new(54.4, 0.0, 26.0)),
    ("Lark Marsh", DVec3::new(59.8, 0.0, 25.6)),
    ("Fenwick Marsh", DVec3::new(54.6, 0.0, 27.2)),
];

const HV_ME_MEAL: DVec3 = DVec3::new(57.2, 0.6, 27.45);

const HV_AT_MEAL: HvSpot = HvSpot {
    folk: HV_MEAL_FOLK,
    extra: &[],
    face: HV_CLOTH,
    turned: &[("Garr Holm", HV_ME_MEAL)],
    bent: &[],
    carry: &[],
    me: HV_ME_MEAL,
    me_face: DVec3::new(57.2, 0.6, 26.3),
    line: false,
    me_in_line: false,
};

/// The keeper reading the custumal out.
const HV_AT_READ: HvSpot = HvSpot {
    carry: &[("Mother Agnet", "book")],
    ..HV_AT_MEAL
};

/// The baker come up with the rest of the bread.
const HV_AT_BREAD: HvSpot = HvSpot {
    extra: &[("Rolf Brisk", DVec3::new(59.0, 0.0, 27.35))],
    turned: &[("Garr Holm", HV_ME_MEAL), ("Rolf Brisk", HV_CLOTH)],
    carry: &[
        ("Mother Agnet", "book"),
        ("Rolf Brisk", "basket"),
        ("Rolf Brisk", "bread"),
    ],
    ..HV_AT_MEAL
};

/// Three in the afternoon: Ostrow by the cart on the headland, the hayward and the reeve
/// along it, the line reaping on in the acre beyond.
const HV_ME_TITHE: DVec3 = DVec3::new(39.6, 0.6, 30.4);

const HV_AT_TITHE: HvSpot = HvSpot {
    folk: &[
        ("Ostrow", DVec3::new(41.2, 0.0, 29.9)),
        ("Lark Marsh", DVec3::new(46.4, 0.0, 29.5)),
        ("Aldous Penn", DVec3::new(48.6, 0.0, 29.9)),
    ],
    extra: &[],
    face: HV_ME_TITHE,
    turned: &[
        ("Lark Marsh", DVec3::new(42.6, 0.0, 28.6)),
        ("Aldous Penn", DVec3::new(55.5, 0.0, 40.0)),
    ],
    bent: &[],
    carry: &[],
    me: HV_ME_TITHE,
    me_face: DVec3::new(41.2, 0.6, 29.9),
    line: true,
    me_in_line: false,
};

/// Six in the evening: everyone in a ring round the last handful, open to the north, the
/// eldest by it.
const HV_RING: &[(&str, DVec3)] = &[
    ("Aldous Penn", DVec3::new(57.19, 0.0, 43.59)),
    ("Garr Holm", DVec3::new(57.61, 0.0, 44.38)),
    ("Corin Wainer", DVec3::new(57.68, 0.0, 45.28)),
    ("Cobb Marsh", DVec3::new(57.39, 0.0, 46.13)),
    ("Hesse Holm", DVec3::new(56.78, 0.0, 46.79)),
    ("Orm Saddler", DVec3::new(55.96, 0.0, 47.15)),
    ("Mira Wainer", DVec3::new(55.06, 0.0, 47.16)),
    ("Tobb Lowe", DVec3::new(54.23, 0.0, 46.8)),
    ("Harl Brand", DVec3::new(53.62, 0.0, 46.14)),
    ("Pell Wainer", DVec3::new(53.32, 0.0, 45.29)),
    ("Ash Lowe", DVec3::new(53.39, 0.0, 44.39)),
    ("Lark Marsh", DVec3::new(53.81, 0.0, 43.6)),
    ("Fenwick Marsh", DVec3::new(56.25, 0.0, 45.55)),
];

const HV_ME_NECK: DVec3 = DVec3::new(54.6, 0.6, 44.1);

const HV_AT_NECK: HvSpot = HvSpot {
    folk: HV_RING,
    extra: &[],
    face: HV_NECK,
    turned: &[("Fenwick Marsh", HV_ME_NECK)],
    bent: &[],
    carry: HV_SICKLES,
    me: HV_ME_NECK,
    me_face: DVec3::new(55.5, 0.6, 45.0),
    line: false,
    me_in_line: false,
};

/// The neck cried: held up high, sickles up all round.
const HV_AT_CRY: HvSpot = HvSpot {
    face: HV_ME_NECK,
    turned: &[],
    carry: &[
        ("you", "neck"),
        ("Garr Holm", "sickle up"),
        ("Corin Wainer", "sickle up"),
        ("Cobb Marsh", "sickle up"),
        ("Orm Saddler", "sickle up"),
        ("Tobb Lowe", "sickle up"),
        ("Harl Brand", "sickle up"),
        ("Ash Lowe", "sickle up"),
    ],
    ..HV_AT_NECK
};

/// Seven: the hock-cart on the green, two at its shafts, the boon before and behind it, the
/// reeve at the cross, the keeper by the supper.
const HV_AT_HOME: HvSpot = HvSpot {
    folk: &[
        ("Garr Holm", DVec3::new(13.2, 0.0, 16.5)),
        ("Harl Brand", DVec3::new(13.2, 0.0, 17.3)),
        ("Pell Wainer", DVec3::new(14.6, 0.0, 15.4)),
        ("Fenwick Marsh", DVec3::new(16.2, 0.0, 15.3)),
        ("Corin Wainer", DVec3::new(17.4, 0.0, 15.6)),
        ("Cobb Marsh", DVec3::new(18.2, 0.0, 16.3)),
        ("Orm Saddler", DVec3::new(18.4, 0.0, 17.4)),
        ("Tobb Lowe", DVec3::new(17.4, 0.0, 18.3)),
        ("Ash Lowe", DVec3::new(19.0, 0.0, 18.5)),
        ("Hesse Holm", DVec3::new(19.5, 0.0, 16.8)),
        ("Mira Wainer", DVec3::new(15.4, 0.0, 18.6)),
        ("Aldous Penn", DVec3::new(12.0, 0.0, 15.1)),
        ("Mother Agnet", DVec3::new(10.3, 0.0, 15.7)),
        ("Lark Marsh", DVec3::new(11.4, 0.0, 18.0)),
    ],
    extra: &[],
    face: DVec3::new(11.0, 0.0, 16.6),
    turned: &[
        ("Aldous Penn", HV_HOCK),
        ("Mother Agnet", HV_HOCK),
        ("Lark Marsh", HV_HOCK),
    ],
    bent: &[],
    carry: &[],
    me: DVec3::new(13.8, 0.6, 14.6),
    me_face: DVec3::new(15.9, 0.6, 16.9),
    line: false,
    me_in_line: false,
};

/// The next morning: the sexton's bell on the headland, the hayward, the gleaners bent in the
/// carted stubble.
const HV_ME_GLEAN: DVec3 = DVec3::new(55.0, 0.6, 33.4);

const HV_AT_GLEAN: HvSpot = HvSpot {
    folk: &[
        ("Lark Marsh", DVec3::new(57.4, 0.0, 30.8)),
        ("Hob Marrow", DVec3::new(53.8, 0.0, 30.2)),
        ("Old Bryn Penn", DVec3::new(52.6, 0.0, 35.4)),
        ("Una Vell", DVec3::new(56.6, 0.0, 38.8)),
        ("Bee Lowe", DVec3::new(60.0, 0.0, 34.2)),
        ("Pell Marrow", DVec3::new(53.2, 0.0, 42.2)),
        ("Ash Lowe", DVec3::new(60.6, 0.0, 40.0)),
    ],
    extra: &[],
    face: HV_STUBBLE,
    turned: &[
        ("Lark Marsh", HV_ME_GLEAN),
        ("Old Bryn Penn", DVec3::new(51.0, 0.0, 37.0)),
        ("Una Vell", DVec3::new(57.6, 0.0, 40.4)),
        ("Bee Lowe", DVec3::new(61.4, 0.0, 33.0)),
        ("Pell Marrow", DVec3::new(51.6, 0.0, 43.2)),
        ("Ash Lowe", DVec3::new(61.8, 0.0, 41.8)),
    ],
    bent: &[
        ("Old Bryn Penn", 0.28),
        ("Una Vell", 0.34),
        ("Bee Lowe", 0.36),
        ("Pell Marrow", 0.3),
        ("Ash Lowe", 0.36),
    ],
    carry: &[("Hob Marrow", "bell")],
    me: HV_ME_GLEAN,
    me_face: DVec3::new(57.4, 0.6, 30.8),
    line: false,
    me_in_line: false,
};

/// Ash Lowe sent off the stubble, upright and walking out.
const HV_AT_OFF: HvSpot = HvSpot {
    folk: &[
        ("Lark Marsh", DVec3::new(57.4, 0.0, 30.8)),
        ("Hob Marrow", DVec3::new(53.8, 0.0, 30.2)),
        ("Old Bryn Penn", DVec3::new(52.6, 0.0, 35.4)),
        ("Una Vell", DVec3::new(56.6, 0.0, 38.8)),
        ("Bee Lowe", DVec3::new(60.0, 0.0, 34.2)),
        ("Pell Marrow", DVec3::new(53.2, 0.0, 42.2)),
        ("Ash Lowe", DVec3::new(52.4, 0.0, 32.2)),
    ],
    turned: &[
        ("Lark Marsh", DVec3::new(52.4, 0.0, 32.2)),
        ("Old Bryn Penn", DVec3::new(51.0, 0.0, 37.0)),
        ("Una Vell", DVec3::new(57.6, 0.0, 40.4)),
        ("Bee Lowe", DVec3::new(61.4, 0.0, 33.0)),
        ("Pell Marrow", DVec3::new(51.6, 0.0, 43.2)),
        ("Ash Lowe", DVec3::new(49.6, 0.0, 28.4)),
    ],
    bent: &[
        ("Old Bryn Penn", 0.28),
        ("Una Vell", 0.34),
        ("Bee Lowe", 0.36),
        ("Pell Marrow", 0.3),
    ],
    ..HV_AT_GLEAN
};

/// The harvest's stations in order: where each puts everyone, its day from the boon's and the
/// hour the shots jump to.
const HV_STATIONS: [(&HvSpot, u64, f64); 6] = [
    (&HV_AT_HORN, 0, 6.02),
    (&HV_AT_MEAL, 0, 12.02),
    (&HV_AT_TITHE, 0, 15.02),
    (&HV_AT_NECK, 0, 18.02),
    (&HV_AT_HOME, 0, 19.02),
    (&HV_AT_GLEAN, 1, 8.02),
];

/// Everyone put at `spot` (SHOT-ONLY), everyone else parked and errands off, the field drawn
/// as the harvest stands, the day's tools in hand. Before this round nobody's there but the
/// player.
fn hv_put(world: &mut World, spot: &HvSpot) -> bool {
    hv_field(world);
    fence_put_player(world, spot.me, spot.me_face);
    if case_before(world) {
        necro_park(world, &[]);
        hv_carry(world, &[], false);
        return true;
    }
    let mut keep: Vec<&str> = spot
        .folk
        .iter()
        .chain(spot.extra.iter())
        .map(|(n, _)| *n)
        .collect();
    if spot.line {
        keep.extend(HV_HANDS);
        keep.extend(HV_BINDERS);
    }
    necro_park(world, &keep);
    for (who, at) in spot.folk.iter().chain(spot.extra.iter()) {
        let face = spot
            .turned
            .iter()
            .find(|(n, _)| n == who)
            .map_or(spot.face, |(_, f)| *f);
        stranger_put(world, who, *at, face);
    }
    if spot.line {
        hv_line(world, spot.me_in_line);
    }
    for (who, a) in spot.bent {
        hv_bend(world, who, *a);
    }
    offices_keep(world, &keep);
    hv_carry(world, spot.carry, spot.line);
    true
}

fn hv_api(world: &mut World, args: Value) -> Value {
    call_api(world, "story.harvest", args).unwrap_or(Value::Null)
}

fn hv_quiet(world: &mut World, quiet: bool) {
    hv_api(world, json!({"act": "quiet", "quiet": quiet}));
}

fn hv_file(world: &mut World) -> &'static str {
    if case_before(world) {
        "dialogue/shared/talk.yarn"
    } else {
        HV_YARN
    }
}

/// The sky at `hour` of the boon's week (Lammas, early August, an English latitude as in R71).
pub(super) fn hv_sky(world: &mut World, day_of_year: f64, hour: f64) {
    let climate = world
        .resource::<TypeRegistry>()
        .resource("Climate")
        .map(|r| r.patch);
    if let Some(patch) = climate {
        let _ = patch(world, json!({"latitude_deg": 52.0}));
    }
    let sky = world
        .resource::<TypeRegistry>()
        .resource("Sky")
        .map(|r| r.patch);
    if let Some(patch) = sky {
        let _ = patch(
            world,
            json!({"hour": hour, "day_of_year": day_of_year, "hours_per_second": 0.0}),
        );
    }
}

/// A jump (once per moment) to `hour` of `day`: the story stopped and hushed, the harvest held
/// till everyone's put, the sky at the hour.
fn hv_jump(world: &mut World, day: u64, hour: f64) {
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    hv_quiet(world, true);
    hv_api(world, json!({"act": "hush"}));
    purge_pass_until(world, day as f64 * 24.0 + hour);
    hv_sky(world, HV_DAY_OF_YEAR + day as f64 - HV_DAY as f64, hour);
    stranger_settle(world);
}

/// Two days before the boon (once): the reeve at the acre's head, the player before them.
fn hv_asking(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        offices_hush(world);
        hv_field(world);
        necro_park(world, &["Aldous Penn"]);
        stranger_put(world, "Aldous Penn", HV_REEVE_ASKS, HV_AT_ASKS);
        offices_keep(world, &["Aldous Penn"]);
        stranger_settle(world);
    }
    if !stranger_settled(world) {
        return false;
    }
    let _ = call_api(world, "story.stop", json!({}));
    offices_hush(world);
    fence_put_player(world, HV_AT_ASKS, HV_REEVE_ASKS + DVec3::Y * 0.6);
    let file = hv_file(world);
    fence_talk(world, "Aldous Penn", file);
    world.resource_mut::<OfficesShot>().with = "Aldous Penn".into();
    let now = law_now(world);
    world.resource_mut::<StandingShot>().talked = Some(now);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// Station `i`'s hour (once): the jump, everyone put there, and the harvest let go on to
/// reach it.
fn hv_station(world: &mut World, i: usize) -> bool {
    static AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let (spot, day, hour) = HV_STATIONS[i];
    if AT.load(std::sync::atomic::Ordering::SeqCst) <= i {
        AT.store(i + 1, std::sync::atomic::Ordering::SeqCst);
        hv_jump(world, HV_DAY + day, hour);
        hv_put(world, spot);
    }
    if !stranger_settled(world) {
        return false;
    }
    hv_put(world, spot);
    hv_quiet(world, false);
    case_show(world, None)
}

/// Half past nine (once): the jump, and the acre let reap from the horn till now.
fn hv_reaping(world: &mut World) -> bool {
    static ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !ONCE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        hv_jump(world, HV_DAY, 9.5);
        hv_put(world, &HV_AT_LINE);
    }
    if !stranger_settled(world) {
        return false;
    }
    hv_put(world, &HV_AT_LINE);
    hv_quiet(world, false);
    case_show(world, None)
}

/// Everyone at `spot` once a station's reached and its barks begun: the harvest held unless a
/// talk is still to come.
fn hv_at(world: &mut World, spot: &HvSpot, panel: Option<&'static str>) -> bool {
    let pending = hv_api(world, json!({}))["pending"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if pending.is_empty() {
        hv_quiet(world, true);
    }
    hv_put(world, spot);
    case_show(world, panel)
}

/// Whether a line or bark with `needle` in it is in the air or has been said.
fn hv_heard(world: &mut World, needle: &str) -> bool {
    if sa_barked(world, needle) {
        return true;
    }
    call_api(world, "story.state", json!({}))
        .ok()
        .and_then(|s| s["all"].as_array().cloned())
        .is_some_and(|runs| {
            runs.iter().any(|r| {
                r["lines"].as_array().is_some_and(|ls| {
                    ls.iter()
                        .any(|l| l["text"].as_str().is_some_and(|t| t.contains(needle)))
                })
            })
        })
}

/// Whether a station's talk is open at its options.
fn hv_talk_open(world: &mut World) -> bool {
    if !law_options(world) {
        return false;
    }
    // The station's barks done with: the talk's shot shows the talk.
    offices_hush(world);
    hv_quiet(world, true);
    world.resource_mut::<CaseShot>().panel = None;
    case_mark(world)
}

/// At the acre's head from the north-east: the reeve before the ripe wheat.
fn hv_ask_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(57.6, 2.4, 25.0), DVec3::new(54.3, 1.0, 30.2))
}

/// Over the boon drawn up on the headland: the hayward with the horn at the wheat's edge.
fn hv_horn_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(60.6, 3.6, 22.4), DVec3::new(55.4, 0.9, 29.4))
}

/// From the acre's corner: the line coming on, stubble and stooks behind it.
fn hv_line_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(61.6, 3.0, 30.8), DVec3::new(55.0, 0.6, 36.6))
}

/// The boon round its cloth from the north, the half-reaped acre beyond.
fn hv_meal_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(58.6, 3.8, 20.2), DVec3::new(57.2, 0.5, 27.4))
}

fn hv_meal_talk_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(60.4, 3.0, 22.6), DVec3::new(57.6, 0.8, 27.2))
}

/// From the headland over the cloth: the keeper with the custumal open.
fn hv_read_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(57.6, 3.0, 29.8), DVec3::new(57.2, 1.0, 25.2))
}

/// Across the stooked strips from the south-west: the boughs, Ostrow's cart on the headland,
/// the acre being reaped beyond.
fn hv_boughs_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(35.8, 3.2, 39.2), DVec3::new(41.8, 0.6, 31.4))
}

fn hv_tithe_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(38.4, 3.6, 36.6), DVec3::new(41.8, 0.8, 29.8))
}

/// The last handful in its ring, from the north.
fn hv_neck_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(57.0, 3.6, 38.4), DVec3::new(55.4, 0.6, 45.0))
}

fn hv_cry_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(52.8, 3.4, 40.2), DVec3::new(55.0, 1.2, 44.8))
}

/// The green from the north-east: the hock-cart drawn up, the cross and the supper beyond.
fn hv_home_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(20.6, 3.4, 11.0), DVec3::new(14.2, 0.9, 16.8))
}

/// From the headland's north-west corner: the sexton's bell, the hayward and the gleaners
/// stooped in the carted stubble.
fn hv_glean_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(49.8, 3.0, 25.6), DVec3::new(56.2, 0.5, 36.2))
}

fn hv_glean_talk_view(_: &mut World) -> (DVec3, DVec3) {
    (DVec3::new(50.6, 2.4, 26.6), DVec3::new(56.8, 0.9, 33.4))
}

/// `editor --headless --size 2560x1440 --shots <dir> --script harvest` (`harvest_before`):
/// round 73, the harvest, in R72's countryside east of the green, the corn ripe (SHOT-ONLY).
/// Two days before, the reeve asks the player to reap at the boon. At six the hayward's horn
/// calls the boon to the reeve's acre; the line reaps across it; at noon the bread comes short
/// and the hands' spokesman asks the player what to do (the keeper reads the custumal and the
/// baker brings the rest); at three Ostrow is carting the shrine's boughed sheaves (set out on
/// what Ostrow owes the player from Rogation); at six the eldest offers the player the last
/// handful and they cry the neck; at seven the hock-cart comes to the cross; the next morning
/// the gleaning bell rings and the hayward sends an able reaper off the stubble. Before this
/// round the corn stands and nobody comes.
pub fn hv_shots(dir: String, before: bool) -> ShotScript {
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
            sa_folk(world, editor);
            bd_folk(world, editor);
            hv_folk(world, editor);
            arms_tables(world);
            wounds_places(world);
            curfew_house(world);
            rev_bakery_props(world);
            sa_props_base(world);
            bd_props_base(world);
            hv_props_base(world);
        }
    };
    let go = move |world: &mut World, ed: &mut Editor| {
        // The editor's markers off: the boon is twenty people and as many markers.
        ed.icons = false;
        let hour = 10.0;
        let day = HV_DAY - 2;
        hv_sky(world, HV_DAY_OF_YEAR - 2.0, hour);
        world.insert_resource(engine::world::GameClock {
            timescale: 0.0,
            first_day_of_year: HV_DAY_OF_YEAR - HV_DAY as f64,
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
        // Received a year ago into Imke Dunmore's household (SHOT-ONLY: R59's reception as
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
        // Rogation walked with the Valley, the stone set back into the wronged strip and its
        // mover named (SHOT-ONLY: R72's walk as done): Ostrow owes the player.
        let stations: Vec<String> = ["cross", "oak", "long_stone", "hedge", "ford", "home"]
            .into_iter()
            .map(String::from)
            .collect();
        engine_script::bounds::restore(
            world,
            engine_script::bounds::Bounds {
                asked: true,
                began: true,
                next: stations.len(),
                sent: stations.len(),
                reached: stations.clone(),
                kept: stations,
                stone: "set_back".into(),
                stone_told: true,
                ford: "shared".into(),
                ended: true,
                walked: true,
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
            "story.offices",
            "story.arms",
            "story.shrine_ale",
            "story.constable",
            "story.bounds",
        ] {
            let _ = call_api(world, q, json!({"act": "quiet", "quiet": true}));
        }
        let _ = call_api(world, "story.warrant", json!({"act": "quiet"}));
        let _ = call_api(world, "story.guild", json!({"act": "quiet"}));
        for q in ["story.revenant", "story.necromancer"] {
            let _ = call_api(world, q, json!({"act": "begin", "day": day as i64 + 60}));
        }
        if let Some(mut r) = world.get_resource_mut::<engine_script::revenant::Revenant>() {
            r.confessed_h = (day as f64 - 9.0) * 24.0 + 23.4;
            r.righted_h = -1.0;
        }
        let at = |v: DVec3| json!([v.x, v.y, v.z]);
        hv_api(
            world,
            json!({"act": "at", "stations": {
                "horn": at(HV_HEAD), "meal": at(HV_CLOTH), "tithe": at(HV_TITHE),
                "neck": at(HV_NECK), "home": at(BD_CROSS), "glean": at(HV_STUBBLE)}}),
        );
        fence_put_player(world, HV_AT_ASKS, HV_REEVE_ASKS + DVec3::Y * 0.6);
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
        hv_before_moments()
    } else {
        hv_moments()
    };
    let director = std::sync::Arc::new(live_director_at(dir.clone(), moments, "conversation"));
    let mut steps = vec![
        Step::Do(Box::new(setup)),
        Step::Tool(crate::editor::Tool::Select),
        Step::Select(""),
        Step::Camera(DVec3::new(57.6, 2.4, 25.0), DVec3::new(54.3, 1.0, 30.2)),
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

/// The harvest shots' moments (round 73).
fn hv_moments() -> Vec<LiveMoment> {
    vec![
        // Two days before: the reeve at the acre's head asks.
        sa_moment!("", |w| law_clock(w) > 3.0 && hv_asking(w), hv_ask_view),
        sa_moment!(
            "",
            |w| {
                (standing_greeted(w) && case_choose(w, "About the boon", None))
                    || case_since(w) > 25.0
            },
            hv_ask_view
        ),
        sa_moment!("r73_00_about_the_boon", |w| case_options(w), hv_ask_view),
        sa_moment!(
            "",
            |w| case_choose(w, "I'll reap.", None) || case_since(w) > 25.0,
            hv_ask_view
        ),
        sa_moment!(
            "",
            |w| stranger_said(w, "Bring your back", 16.0) && case_since(w) > 1.5,
            hv_ask_view
        ),
        // The boon day, six: the hayward's horn.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && hv_station(w, 0),
            hv_horn_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "Sickles up") && hv_at(w, &HV_AT_HORN, None)) || case_since(w) > 40.0
            },
            hv_horn_view
        ),
        sa_moment!("r73_01_sickles_up", |w| case_since(w) > 1.0, hv_horn_view),
        // Half past nine: the line across the acre.
        sa_moment!("", |w| case_since(w) > 2.0 && hv_reaping(w), hv_line_view),
        sa_moment!(
            "",
            |w| case_since(w) > 3.0 && hv_at(w, &HV_AT_LINE, None),
            hv_line_view
        ),
        sa_moment!(
            "r73_02_the_reaping_line",
            |w| case_since(w) > 1.5,
            hv_line_view
        ),
        // Noon: the boon meal comes short.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && hv_station(w, 1),
            hv_meal_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "loaves to") && hv_at(w, &HV_AT_MEAL, None)) || case_since(w) > 40.0
            },
            hv_meal_view
        ),
        sa_moment!(
            "r73_03_the_customs_three_to_two",
            |w| case_since(w) > 1.0,
            hv_meal_view
        ),
        sa_moment!(
            "",
            |w| (hv_talk_open(w) && hv_at(w, &HV_AT_MEAL, None)) || case_since(w) > 60.0,
            hv_meal_talk_view
        ),
        sa_moment!(
            "r73_04_short_bread_on_a_boon_day",
            |w| case_options(w),
            hv_meal_talk_view
        ),
        sa_moment!(
            "",
            |w| {
                (case_choose(w, "Mother Agnet keeps", None) && hv_at(w, &HV_AT_READ, None))
                    || case_since(w) > 25.0
            },
            hv_read_view
        ),
        sa_moment!(
            "r73_05_the_keepers_reading_it_out",
            |w| stranger_said(w, "The keeper's reading", 16.0),
            hv_read_view
        ),
        // The reeve's word follows the talk at once: the shot waits on it said, not in the air.
        sa_moment!(
            "",
            |w| {
                (hv_heard(w, "The book's the book") && hv_at(w, &HV_AT_BREAD, None))
                    || case_since(w) > 25.0
            },
            hv_meal_view
        ),
        sa_moment!(
            "r73_06_the_books_the_book",
            |w| case_since(w) > 0.6,
            hv_meal_view
        ),
        // Three: Ostrow's cart and the shrine's sheaves.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && hv_station(w, 2),
            hv_boughs_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "Every tenth sheaf") && hv_at(w, &HV_AT_TITHE, None))
                    || case_since(w) > 40.0
            },
            hv_boughs_view
        ),
        sa_moment!(
            "r73_07_every_tenth_sheaf",
            |w| case_since(w) > 1.0,
            hv_boughs_view
        ),
        sa_moment!(
            "",
            |w| (hv_talk_open(w) && hv_at(w, &HV_AT_TITHE, None)) || case_since(w) > 60.0,
            hv_tithe_view
        ),
        sa_moment!(
            "r73_08_the_wind_blew_the_boughs_on",
            |w| case_options(w),
            hv_tithe_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "I gave you your barley back", None) || case_since(w) > 25.0,
            hv_tithe_view
        ),
        sa_moment!(
            "",
            |w| {
                (stranger_said(w, "...You did", 16.0) && {
                    offices_hush(w);
                    hv_at(w, &HV_AT_TITHE, None)
                }) || case_since(w) > 25.0
            },
            hv_tithe_view
        ),
        sa_moment!("r73_09_out_they_go", |w| case_since(w) > 1.2, hv_tithe_view),
        // Six: the last handful.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && hv_station(w, 3),
            hv_neck_view
        ),
        sa_moment!(
            "",
            |w| (hv_talk_open(w) && hv_at(w, &HV_AT_NECK, None)) || case_since(w) > 60.0,
            hv_neck_view
        ),
        sa_moment!(
            "r73_10_one_handful_left_standing",
            |w| case_options(w),
            hv_neck_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "Give me the sickle", None) || case_since(w) > 25.0,
            hv_neck_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "I have 'un", None) || case_since(w) > 25.0,
            hv_neck_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "A neck!", None) || case_since(w) > 25.0,
            hv_neck_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "Hurrah! Hurrah for the neck") && hv_at(w, &HV_AT_CRY, None))
                    || case_since(w) > 40.0
            },
            hv_cry_view
        ),
        sa_moment!(
            "r73_11_hurrah_for_the_neck",
            |w| case_since(w) > 1.0,
            hv_cry_view
        ),
        // Seven: the hock-cart at the cross.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && hv_station(w, 4),
            hv_home_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "Fat beef and frumenty") && hv_at(w, &HV_AT_HOME, None))
                    || case_since(w) > 40.0
            },
            hv_home_view
        ),
        sa_moment!(
            "r73_12_the_harvests_home",
            |w| case_since(w) > 1.0,
            hv_home_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "Crown the cart") && hv_at(w, &HV_AT_HOME, Some("harvest")))
                    || case_since(w) > 40.0
            },
            hv_home_view
        ),
        sa_moment!(
            "r73_13_crown_the_cart",
            |w| case_since(w) > 1.0,
            hv_home_view
        ),
        // The next morning: the gleaning.
        sa_moment!(
            "",
            |w| case_since(w) > 2.0 && hv_station(w, 5),
            hv_glean_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "That's the gleaning bell") && hv_at(w, &HV_AT_GLEAN, None))
                    || case_since(w) > 40.0
            },
            hv_glean_view
        ),
        sa_moment!(
            "r73_14_the_gleaning_bell",
            |w| case_since(w) > 1.0,
            hv_glean_view
        ),
        sa_moment!(
            "",
            |w| (hv_talk_open(w) && hv_at(w, &HV_AT_GLEAN, None)) || case_since(w) > 60.0,
            hv_glean_talk_view
        ),
        sa_moment!(
            "r73_15_gleanings_for_the_old",
            |w| case_options(w),
            hv_glean_talk_view
        ),
        sa_moment!(
            "",
            |w| case_choose(w, "Ash Lowe had their penny", None) || case_since(w) > 25.0,
            hv_glean_talk_view
        ),
        sa_moment!(
            "",
            |w| {
                (sa_barked(w, "A penny a day for a week") && hv_at(w, &HV_AT_OFF, Some("harvest")))
                    || case_since(w) > 40.0
            },
            hv_glean_view
        ),
        sa_moment!(
            "r73_16_off_the_stubble",
            |w| case_since(w) > 1.0,
            hv_glean_view
        ),
    ]
}

/// The same places and hours before this round.
fn hv_before_moments() -> Vec<LiveMoment> {
    vec![
        sa_moment!("", |w| law_clock(w) > 3.0 && hv_asking(w), hv_ask_view),
        sa_moment!(
            "r73b_00_nothing_about_a_boon",
            |w| standing_greeted(w) && case_since(w) > 3.0,
            hv_ask_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 1.0 && hv_station(w, 0),
            hv_horn_view
        ),
        sa_moment!(
            "r73b_01_the_acre_at_six",
            |w| case_since(w) > 10.0,
            hv_horn_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 1.0 && hv_station(w, 1),
            hv_meal_view
        ),
        sa_moment!("r73b_02_noon", |w| case_since(w) > 10.0, hv_meal_view),
        sa_moment!(
            "",
            |w| case_since(w) > 1.0 && hv_station(w, 3),
            hv_neck_view
        ),
        sa_moment!(
            "r73b_03_six_in_the_evening",
            |w| case_since(w) > 10.0,
            hv_neck_view
        ),
        sa_moment!(
            "",
            |w| case_since(w) > 1.0 && hv_station(w, 5),
            hv_glean_view
        ),
        sa_moment!(
            "r73b_04_the_next_morning",
            |w| case_since(w) > 10.0,
            hv_glean_view
        ),
    ]
}
