//! The night watch's "Who goes there?" (Round 45, research §50).
//!
//! After dark NPC AI's watchmen walk their rounds with a lantern and ask anyone abroad who they
//! are (`challenge`, `engine_npc::watch`), the old law of watch and ward: the Statute of
//! Winchester (1285) had every town's watch arrest a stranger passing by night "until
//! morning", and "if no suspicion be found he shall go quit". The law answers for the player:
//!
//! * **Asked.** law.yarn's `WhoGoesThere` runs, the watchman its owner. NPC AI's question
//!   keeps him facing them for its own wait; if that runs out (`unanswered`) with the talk still
//!   going, the law holds him where he stands (NPC AI's `go_to` errand, [`NIGHT_ERRAND`], which
//!   outranks his round) until it ends. Asked again by one who let them pass tonight ([`KNOWN_H`]), he waves them on
//!   (`PassAgain`) without a talk.
//! * **Passed** (`answered`: NPC AI's `passed`, back to his round): a lodging in the region
//!   (the story's `lodging` fact names a place there: a farm they board at, an inn they took a
//!   bed in), a word that passes a persuade check (harder in the dark with no light on them but
//!   his own lantern's, as nightwalkers without a light were suspect, or once they have walked
//!   off from the watch in the region), or a few chits ([`BRIBE`]: a London watchman took two
//!   shillings to let a nightwalker go).
//! * **Held till morning** (a failed word, or "That's no business of yours"): he walks them to
//!   the region's lockup as for the days (bounty.rs's walk; running is running from the watch),
//!   but locked in they wait only till [`MORNING_H`]: nothing is owed, nothing settled, the
//!   game's jail takes no toll. At first light their pack is turned out: nothing found, they go
//!   free (`Morning`); stolen goods are taken back and charged as a theft he saw, and he asks
//!   for it there and then (`MorningFound`, then the stop's choice: pay, the days, run).
//!   Without a lockup they wait the night out where they are.
//! * **Walked off** (NPC AI's `evaded`: past its reach without a word) is counted against the
//!   region ([`super::Region::evaded`], saved): the next watchman there has heard of it ("You
//!   again") and is harder to talk round.

use bevy_ecs::prelude::*;
use engine_core::math::DVec3;
use engine_core::prelude::{ChildOf, Transform};
use engine_core::registry::call_api;
use serde_json::{Value as Json, json};

use super::{
    Charge, LAW_FILE, Law, Stop, THEFT, confiscate, door, has_api, lockup, name_of, region_of, say,
    stolen_goods, take_in,
};
use crate::quest_world::{game_hours, player, pos_of};

/// Chits a watchman takes to see nobody.
pub const BRIBE: u64 = 5;
/// The hour a night's hold ends (game hours since midnight).
pub const MORNING_H: f64 = 6.0;
/// Light on them below this (lux; a candle at arm's length), but for his own lantern: out in
/// the dark.
pub const DARK_LUX: f64 = 1.0;
/// A watchman who let them pass waves them on for this long (game hours).
pub const KNOWN_H: f64 = 8.0;
/// His errand while he stands asking.
pub const NIGHT_ERRAND: &str = "law.night";
pub const ASK_NODE: &str = "WhoGoesThere";
pub const FOUND_NODE: &str = "MorningFound";

/// A night watchman asking who they are, and their talk.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub guard: Entity,
    pub guard_name: String,
    pub region: String,
    /// The conversation's id.
    pub talk: Option<u64>,
    /// No light on them but his lantern's.
    pub dark: bool,
    /// Answered to his liking (`answered` sent).
    pub passed: bool,
}

/// NPC AI's watchman has asked who goes there.
pub(super) fn challenged(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) {
    let Some(guard) = ev.target else {
        return;
    };
    {
        let law = world.resource::<Law>();
        if law.stop.is_some() || law.escort.is_some() || law.asked.is_some() {
            return;
        }
    }
    let at = pos_of(world, me);
    let region = region_of(world, &ev.place, at);
    let guard_name = name_of(world, guard);
    let now = game_hours(world);
    // He let them pass already tonight.
    let known = world
        .resource::<Law>()
        .passed_by
        .iter()
        .any(|(g, h)| *g == guard_name && now - h < KNOWN_H);
    if known || guard_name.is_empty() {
        answered(world, me, guard);
        if known {
            say(world, &guard_name, "PassAgain");
        }
        world.resource_mut::<Law>().note(format!(
            "{} asked who goes there: {}",
            if guard_name.is_empty() {
                "the watch"
            } else {
                guard_name.as_str()
            },
            if known {
                "he knows them from earlier, and waves them on"
            } else {
                "answered (a watchman with no name: no talk)"
            }
        ));
        return;
    }
    // In the watch's colours and not seen through (Round 51): one of their own, waved on.
    if crate::disguise::passes_as_watch(world, guard) {
        answered(world, me, guard);
        say(world, &guard_name, "PassBrother");
        world.resource_mut::<Law>().note(format!(
            "{guard_name} asked who goes there: takes them for one of the watch, and waves them on"
        ));
        return;
    }
    let dark = in_the_dark(world, me, guard);
    {
        // (Before the talk starts: its first lines ask the law about it.)
        let mut law = world.resource_mut::<Law>();
        law.note(format!(
            "{guard_name} asks who goes there in {region}{}",
            if dark { ", out in the dark" } else { "" }
        ));
        law.asked = Some(Asked {
            guard,
            guard_name: guard_name.clone(),
            region,
            talk: None,
            dark,
            passed: false,
        });
    }
    match call_api(
        world,
        "story.start",
        json!({"path": LAW_FILE, "node": ASK_NODE, "owner": guard_name}),
    ) {
        Ok(r) => {
            if let Some(a) = world.resource_mut::<Law>().asked.as_mut() {
                a.talk = r["id"].as_u64();
            }
        }
        Err(e) => {
            let mut law = world.resource_mut::<Law>();
            law.asked = None;
            law.note(format!("the watchman's question wouldn't start: {e}"));
        }
    }
}

/// Walked off from the question: counted against the region, and the talk is over.
pub(super) fn evaded(world: &mut World, ev: &engine_world::StoryEvent, me: Entity) {
    // Held (or stopped), the law has them already: its own walk counts running.
    {
        let law = world.resource::<Law>();
        if law.escort.is_some() || law.stop.is_some() {
            return;
        }
    }
    let at = pos_of(world, me);
    let asked = world.resource::<Law>().asked.clone();
    let region = asked
        .as_ref()
        .map(|a| a.region.clone())
        .unwrap_or_else(|| region_of(world, &ev.place, at));
    let who = ev.target.map(|g| name_of(world, g)).unwrap_or_default();
    if let Some(id) = asked.as_ref().and_then(|a| a.talk) {
        let _ = call_api(world, "story.stop", json!({"id": id}));
    }
    let dark = asked.as_ref().is_some_and(|a| a.dark);
    crate::curfew::met(world, &who, "evaded", dark);
    let mut law = world.resource_mut::<Law>();
    law.asked = None;
    let r = law.regions.entry(region.clone()).or_default();
    r.evaded += 1;
    let n = r.evaded;
    law.note(format!(
        "walked off from {}'s question ({n} in {region})",
        if who.is_empty() { "the watch" } else { &who }
    ));
}

/// NPC AI's challenge ended its own way (`passed`, `unanswered`). Its wait for an answer run
/// out while the law's talk is still going, the law holds the watchman there itself (until
/// then NPC AI's question keeps him facing them, his lantern up); with no talk, words only.
pub(super) fn ended(world: &mut World, ev: &engine_world::StoryEvent) {
    let asked = world.resource::<Law>().asked.clone();
    if let Some(a) = asked {
        if ev.kind == "unanswered" && world.resource::<Law>().holding.is_none() {
            hold(world, a.guard);
            world.resource_mut::<Law>().holding = Some(a.guard);
        }
        return;
    }
    let law = world.resource::<Law>();
    if law.escort.is_some() || ev.kind != "unanswered" {
        return;
    }
    let who = ev.target.map(|g| name_of(world, g)).unwrap_or_default();
    world.resource_mut::<Law>().note(format!(
        "no answer for {}: he let them be",
        if who.is_empty() { "the watch" } else { &who }
    ));
}

/// A frame of the night: a morning's find asked about, the question's talk over, a watchman no
/// longer needed let go.
pub(super) fn step(world: &mut World) {
    if let Some((g, name, region)) = world.resource_mut::<Law>().found.take() {
        found_talk(world, g, &name, &region);
    }
    let asked = world.resource::<Law>().asked.clone();
    if let Some(a) = asked
        && super::talk_over(world, a.talk)
    {
        let mut law = world.resource_mut::<Law>();
        law.asked = None;
        if !a.passed {
            law.note(format!(
                "{}'s question ended unanswered",
                a.guard_name.as_str()
            ));
        }
    }
    let Some(g) = world.resource::<Law>().holding else {
        return;
    };
    let law = world.resource::<Law>();
    let busy = law.asked.as_ref().is_some_and(|a| a.guard == g)
        || law.stop.as_ref().is_some_and(|s| s.guard == g)
        || law.escort.as_ref().is_some_and(|e| e.guard == g)
        || law.found.is_some();
    if !busy {
        world.resource_mut::<Law>().holding = None;
        super::let_go(world, g);
    }
}

/// Tells NPC AI they answered (`answered`: its watchman goes back to his round).
fn answered(world: &mut World, me: Entity, guard: Entity) {
    let name = name_of(world, guard);
    let now = game_hours(world);
    {
        let mut law = world.resource_mut::<Law>();
        law.passed_by
            .retain(|(g, h)| *g != name && now - h < KNOWN_H);
        if !name.is_empty() {
            law.passed_by.push((name, now));
        }
    }
    if let Some(mut m) =
        world.get_resource_mut::<bevy_ecs::message::Messages<engine_world::StoryEvent>>()
    {
        m.write(engine_world::StoryEvent {
            kind: "answered".into(),
            actor: Some(me),
            target: Some(guard),
            item: String::new(),
            place: String::new(),
            amount: 0.0,
        });
    }
}

/// `story.law {act: "answer"}`: the watchman is satisfied.
pub(super) fn answer(world: &mut World) -> Json {
    let (Some(a), Some(me)) = (world.resource::<Law>().asked.clone(), player(world)) else {
        return json!({"ok": false, "why": "No watchman is asking."});
    };
    answered(world, me, a.guard);
    {
        let mut law = world.resource_mut::<Law>();
        if let Some(x) = law.asked.as_mut() {
            x.passed = true;
        }
        law.note(format!("{} lets them pass", a.guard_name));
    }
    // After the curfew bell it goes in the night book (Round 67).
    crate::curfew::met(world, &a.guard_name, "passed", a.dark);
    json!({"ok": true})
}

/// `story.law {act: "bribe"}`: [`BRIBE`] chits, and he saw nobody.
pub(super) fn bribe(world: &mut World) -> Json {
    let Some(a) = world.resource::<Law>().asked.clone() else {
        return json!({"ok": false, "why": "No watchman is asking."});
    };
    if has_api(world, "rpg.pay") {
        match call_api(
            world,
            "rpg.pay",
            json!({"amount": BRIBE, "to": a.guard_name}),
        ) {
            Ok(r) if r["ok"] == json!(false) => return json!({"ok": false, "why": r["why"]}),
            Err(e) => return json!({"ok": false, "why": e}),
            _ => {}
        }
    }
    // (Before the answer: the night book keeps it as bought, not passed.)
    crate::curfew::met(world, &a.guard_name, "bribed", a.dark);
    answer(world);
    world
        .resource_mut::<Law>()
        .note(format!("{BRIBE} chits to {} to see nobody", a.guard_name));
    json!({"ok": true, "paid": BRIBE})
}

/// `story.law {act: "hold"}`: held till morning. He walks them to the region's lockup (they
/// wait the night out there); without one, or already in it, the night passes where they are.
pub(super) fn hold_till_morning(world: &mut World) -> Json {
    let Some(a) = world.resource::<Law>().asked.clone() else {
        return json!({"ok": false, "why": "No watchman is asking."});
    };
    let cell = lockup(world, &a.region);
    let planning = world.contains_resource::<crate::quest_play::Planning>();
    world.resource_mut::<Law>().asked = None;
    crate::curfew::met(world, &a.guard_name, "held", a.dark);
    if let (Some(c), false) = (&cell, planning) {
        let stop = Stop {
            guard: a.guard,
            guard_name: a.guard_name.clone(),
            region: a.region.clone(),
            crime: String::new(),
            talk: None,
            sanctuary: false,
        };
        if let Some(out) = take_in(world, c, &stop, &a.region, 0, "", true) {
            return out;
        }
    }
    if let Some(c) = &cell {
        crate::quest_play::put_player(world, c.feet);
        door(world, &c.door, false);
    }
    let hours = until_morning(world);
    let at = cell.as_ref().map(|c| c.id.clone()).unwrap_or_default();
    let found = search(world, &a.region, &a.guard_name, &at);
    if let Some(c) = &cell {
        door(world, &c.door, true);
    }
    if found.is_empty() {
        say(world, &a.guard_name, "Morning");
    } else {
        // Asked about once this talk is over.
        world.resource_mut::<Law>().found = Some((a.guard, a.guard_name.clone(), a.region));
    }
    json!({"ok": true, "held_hours": hours, "found": found})
}

/// The night passes, to [`MORNING_H`]: the hours waited.
pub(super) fn until_morning(world: &mut World) -> f64 {
    let hours = (MORNING_H - game_hours(world)).rem_euclid(24.0);
    crate::quest_world::wait_hours(world, hours);
    hours
}

/// First light: their pack turned out. Stolen goods are taken back and charged as a theft the
/// watchman saw ([`THEFT`] and half their worth): what was found, in words ("" nothing).
pub(super) fn search(world: &mut World, region: &str, guard_name: &str, place: &str) -> String {
    let goods = stolen_goods(world);
    if goods.is_empty() {
        world.resource_mut::<Law>().note(format!(
            "let out at first light in {region}: nobody had a word against them"
        ));
        return String::new();
    }
    let worth: u64 = goods.iter().map(|g| g.3).sum();
    let taken = confiscate(world);
    let chits = THEFT + worth / 2;
    let hours = game_hours(world);
    let mut law = world.resource_mut::<Law>();
    let r = law.regions.entry(region.to_string()).or_default();
    r.bounty += chits;
    if !r.open.iter().any(|c| c == "theft") {
        r.open.push("theft".into());
    }
    r.charges.push(Charge {
        crime: "theft".into(),
        chits,
        place: place.to_string(),
        witness: guard_name.to_string(),
        goods: taken.clone(),
        hours,
        ..Default::default()
    });
    let total = r.bounty;
    law.note(format!(
        "pack turned out at first light: {taken}; theft {chits} chits, {total} owed in {region}"
    ));
    taken
}

/// The watchman asks for what the morning's search found: law.yarn `MorningFound`, then the
/// stop's choice (pay, the days, run).
pub(super) fn found_talk(world: &mut World, guard: Entity, guard_name: &str, region: &str) {
    hold(world, guard);
    {
        let mut law = world.resource_mut::<Law>();
        law.holding = Some(guard);
        law.stop = Some(Stop {
            guard,
            guard_name: guard_name.to_string(),
            region: region.to_string(),
            crime: "theft".into(),
            talk: None,
            sanctuary: false,
        });
    }
    let talk = call_api(
        world,
        "story.start",
        json!({"path": LAW_FILE, "node": FOUND_NODE, "owner": guard_name}),
    )
    .ok()
    .and_then(|r| r["id"].as_u64());
    if let Some(s) = world.resource_mut::<Law>().stop.as_mut() {
        s.talk = talk;
    }
}

/// Holds the watchman where he stands, facing them (NPC AI's `go_to` errand; nothing to do
/// without NPC AI).
fn hold(world: &mut World, guard: Entity) {
    if !has_api(world, "npc.errand") {
        return;
    }
    let (Some(at), Some(p)) = (
        pos_of(world, guard),
        player(world).and_then(|p| pos_of(world, p)),
    ) else {
        return;
    };
    let _ = call_api(
        world,
        "npc.errand",
        json!({
            "who": guard.to_bits(),
            "task": "go_to",
            "at": [at.x, at.y, at.z],
            "facing": [p.x, p.y, p.z],
            "name": NIGHT_ERRAND,
        }),
    );
}

/// Out in the dark: the light on them (the game's measure, [`engine_world::LightOnBody`]) less
/// what the watchman's own lantern throws (lights he carries: lumens over the sphere, faded to
/// their range, as the measure counts them) is under [`DARK_LUX`]. Not without a measure.
pub fn in_the_dark(world: &mut World, me: Entity, guard: Entity) -> bool {
    let Some(lux) = world
        .get::<engine_world::LightOnBody>(me)
        .map(|l| f64::from(l.lux))
    else {
        return false;
    };
    let Some(at) = pos_of(world, me) else {
        return false;
    };
    let chest = at + DVec3::Y * (1.15 - crate::quest_world::lift_of(world, me));
    let Some(him) = crate::cutscene::world_pose(world, guard) else {
        return lux < DARK_LUX;
    };
    // (Where each is in his hand: his pose and the light's own place on him.)
    let carried: Vec<(DVec3, f64, f64)> = world
        .query::<(&Transform, &engine_render::PointLight, &ChildOf)>()
        .iter(world)
        .filter(|(_, _, c)| c.0 == guard)
        .map(|(t, l, _)| {
            (
                him.transform_point(t.translation),
                f64::from(l.intensity_lm),
                f64::from(l.range),
            )
        })
        .collect();
    let mut his = 0.0;
    for (p, lm, range) in carried {
        let d = p.distance(chest).max(0.3);
        let fade = if range > 0.0 {
            let x = (d / range).clamp(0.0, 1.0);
            (1.0 - x.powi(4)).max(0.0).powi(2)
        } else {
            1.0
        };
        his += lm / (4.0 * std::f64::consts::PI * d * d) * fade;
    }
    lux - his < DARK_LUX
}

/// The story's `lodging` fact (a place id: where they board or took a bed) as that place's name
/// when it is in `region`; "" otherwise.
pub fn lodging(world: &mut World, region: &str) -> String {
    let Some(id) = world
        .get_resource::<crate::story::StoryFacts>()
        .and_then(|f| f.values.get("lodging"))
        .and_then(Json::as_str)
        .map(str::to_string)
    else {
        return String::new();
    };
    let Some(p) = world
        .get_resource::<crate::quest_world::StoryWorld>()
        .and_then(|sw| sw.place(&id).cloned())
    else {
        return String::new();
    };
    let at = crate::quest_world::place_center(world, &p);
    if region_of(world, &id, at) == region {
        p.title()
    } else {
        String::new()
    }
}
