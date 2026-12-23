//! Halfbell's gate at night (the wiki's Stealth, "Disguises": "A disguise that inherits access
//! gets you through doors that need a uniform, a seal or a password, until somebody checks";
//! Thievery: "A disguise only fixes how you look. You may still need the access seal, a reason
//! to be there, your supervisor's name").
//!
//! * **Shut at nine.** The caravanserai's guards swing the gate's leaves shut and drop the bar
//!   across them at [`SHUT_H`], and it comes off at dawn ([`OPEN_H`]). One of them must be
//!   awake by the gate to bar it: take them both down before nine and it stands open all night.
//! * **The night's word.** Imke Dunmore chalks a word for the night on the slate behind her
//!   counter ([`word_for`]: a new one each day from dawn), and the guard who bars the gate says
//!   it to the other, low ("Barred. Word tonight's kestrel."). Read the slate, or be within
//!   [`OVERHEAR_M`] of the guard at nine (a shut gate is no wall to a voice), and the hero knows
//!   it until dawn ([`NightWords`], kept in saves; story event `word_learned`).
//! * **Calling at the gate.** Outside it barred, E calls the gate. A guard comes to the inside
//!   of it ("Gate's barred till dawn. Who's there?") and the hero answers with the best they
//!   have: tonight's word opens it; so does a Halfbell token (Imke gives them to the carters who
//!   come in late; one in a pocket can be lifted), or a Warden of the Seal's surcoat, which no
//!   gate guard argues with. A watch coat good enough to pass to most eyes ([`COAT_PASSES`])
//!   gets "Don't know your face. Go on, quick", and then the guards look closer, as all who
//!   wear the real thing do at a face they don't know in it (NPC AI's disguises); a worse one
//!   is seen through, and in the watch's colours that is impersonating the watch. Last night's
//!   word gets "That was last night's" and a guard watchful all night ([`crate::watch`]).
//!   Nothing at all: "Wait for dawn". Story events `gate_called`, `gate_opened` and
//!   `gate_refused` (item: how the hero answered).
//! * **Once through.** The guard swings the leaves open, stands aside for the hero, and shuts
//!   and bars them behind ("Barred again"). From inside, a guard lets the hero out the same way.
//!   With no guard awake near, the bar can be lifted by hand (`gate_unbarred`); a guard who
//!   finds it off at night puts it back and is watchful till dawn (`gate_found_open`).
//! * **Shut on the hue.** A hue and cry after the hero at Halfbell or within [`LOCK_M`] of the
//!   gate (the NPC module's law), or an alarm raised near (a horn, a bell), and whoever of
//!   Halfbell is up runs to the gate and shuts and bars it, day or night ("Shut the gate!
//!   Nobody out!"), and stands by it: nobody is let in or out, whatever word they have ("There's
//!   a hue out"), until [`HUE_LOCK_H`] after the hue is over or [`ALARM_LOCK_H`] after the
//!   alarm (the wiki's Crime, "Getting caught": "Guards call others, close gates"). Story events
//!   `gate_shutting`, `gate_shut` (item `hue` or `alarm`) and `gate_open` (`all_clear`).
//!
//! As the caravanserais of the old roads, whose gates were shut at nightfall and opened for no
//! one before dawn without the gatekeeper's leave, and the night watch's watchword, given out at
//! the setting of the watch and changed every night, so that a word overheard lasts one night;
//! and the walled town's gates shut on the hue and cry, so the felon could not get out.

use bevy_ecs::message::{MessageCursor, Messages};
use engine::prelude::*;
use engine::world::interact::{Interact, Interactable};
use engine::world::interior::{Portal, PortalKind};
use engine::world::{GameClock, SpokenLine, StoryEvent, hour_in};
use engine_npc::NpcBrain;
use engine_npc::days::{Activity, ResidentState};
use engine_rpg::{Belongings, Disguised};
use engine_ui::toast::{self, ToastKind};
use serde::{Deserialize, Serialize};

use crate::builder::{Builder, timber};
use crate::doors::Hinged;
use crate::flow::hero;
use crate::searches::{let_go, name_of};
use crate::stage::prop;

/// The gate is barred from nine at night ...
pub const SHUT_H: f64 = 21.0;
/// ... till dawn.
pub const OPEN_H: f64 = 6.0;
/// The gate's guards: those keeping watch this near its middle (m).
pub const GUARD_M: f64 = 16.0;
/// The word said low at the barring is heard this far from the one who says it (m).
pub const OVERHEAR_M: f64 = 10.0;
/// A watch coat this good (to most eyes) passes the gate guard, who doesn't know the face.
pub const COAT_PASSES: f32 = 0.6;
/// The token Imke gives the carters who come in after dark.
pub const TOKEN: &str = "halfbell_token";
/// The leaves, the bar, the slate (by name).
pub const LEAVES: [&str; 2] = ["halfbell gate south leaf", "halfbell gate north leaf"];
pub const BAR: &str = "halfbell gate bar";
pub const SLATE: &str = "halfbell word slate";

/// The words Imke chalks, one a night, round and round.
pub const WORDS: [&str; 16] = [
    "kestrel",
    "hollyhock",
    "barley",
    "wether",
    "flint",
    "mallow",
    "sorrel",
    "tansy",
    "furrow",
    "bramble",
    "linden",
    "thistle",
    "lantern",
    "harrow",
    "comfrey",
    "rowan",
];

/// Each leaf's half size (m): two leaves fill the opening between the piers.
const LEAF_HALF: [f32; 2] = [1.1, 1.6];
/// The prompts' reach (m).
const CALL_REACH_M: f32 = 2.6;
/// The guard is given this long to come to the gate (s), then answers from where it is ...
const ARRIVE_S: f32 = 10.0;
/// ... asks, and the hero answers after this long (s) ...
const ASK_S: f32 = 2.6;
/// ... and the guard says yes or no after this (s).
const VERDICT_S: f32 = 2.4;
/// Through: this far past the gate (m), the way they were going.
const THROUGH_M: f64 = 2.5;
/// The guard holds it open this long at most (s) ...
const HELD_S: f32 = 45.0;
/// ... or until the hero has gone this far off (m).
const AWAY_M: f64 = 12.0;
/// A bar lifted by hand at night is found by a guard by the gate after this long (s).
const FOUND_OFF_S: f64 = 4.0;
/// The gate isn't shut on the hero standing this near its line (m).
const CLEAR_M: f64 = 1.4;
/// A hue after the hero, or an alarm raised, this near the gate shuts it, day or night (m).
pub const LOCK_M: f64 = 60.0;
/// The gate stays shut this long after an alarm (game hours) ...
pub const ALARM_LOCK_H: f64 = 1.0;
/// ... and this long after the hue after the hero is over.
pub const HUE_LOCK_H: f64 = 0.25;
/// Who of Halfbell runs to shut it (person ids), the first of them up: the hands, the gate
/// guards (whom the hue sends after the culprit first), the lockup's keeper.
pub const SHUTTERS: [&str; 5] = ["pim", "rook", "vessa", "hob", "corran"];
/// From this far (m) ...
const SHUTTER_M: f64 = 45.0;
/// ... and it is shut from this near the gate's answer spot (m), or after this long (s).
const SHUT_REACH_M: f64 = 1.4;
const SHUT_S: f32 = 14.0;
/// The word is said at the barring only in its first hours (a load at two in the morning
/// bars it without a word).
const SAY_WORD_FOR_H: f64 = 1.5;

/// The gate: its middle on the ground, the way into the yard, and the way along the wall.
#[derive(Component, Debug, Clone, Copy)]
pub struct Gate {
    pub middle: DVec3,
    pub inward: Vec3,
    pub along: Vec3,
}

/// One of the gate's two leaves (a hinged door, [`crate::doors`]).
#[derive(Component, Debug, Clone, Copy)]
pub struct GateLeaf;

/// The bar: across the leaves at night, on the ground by the wall by day.
#[derive(Component, Debug, Clone, Copy)]
pub struct GateBar {
    pub across: Transform,
    pub aside: Transform,
}

/// The gate's prompts: outside (call the gate) and inside (be let out, or lift the bar).
#[derive(Component, Debug, Clone, Copy)]
pub struct GatePrompt {
    pub inside: bool,
}

/// The slate behind Imke's counter with the night's word on it.
#[derive(Component, Debug, Clone, Copy)]
pub struct WordSlate;

/// The nights whose word the hero knows ([`night_of`]). Kept in saves.
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NightWords {
    pub known: Vec<i64>,
}

impl NightWords {
    /// Whether the hero knows the word of `night`.
    pub fn knows(&self, night: i64) -> bool {
        self.known.contains(&night)
    }

    /// The latest night before `night` whose word the hero knows.
    pub fn stale(&self, night: i64) -> Option<i64> {
        self.known.iter().copied().filter(|&n| n < night).max()
    }

    /// The word of `night` learned; whether it is news.
    pub fn learn(&mut self, night: i64) -> bool {
        if self.knows(night) {
            return false;
        }
        self.known.push(night);
        self.known.sort_unstable();
        if self.known.len() > 8 {
            self.known.remove(0);
        }
        true
    }
}

/// How the hero answered the gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Word,
    Token,
    Seal,
    Coat,
    StaleWord,
    Nothing,
    /// From inside: let out.
    Out,
}

impl How {
    pub fn word(self) -> &'static str {
        match self {
            How::Word => "word",
            How::Token => "token",
            How::Seal => "seal",
            How::Coat => "coat",
            How::StaleWord => "stale_word",
            How::Nothing => "nothing",
            How::Out => "out",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Coming,
    Asked,
    Answered,
    Open,
    Done,
}

#[derive(Debug, Clone, Copy)]
struct Call {
    guard: Option<Entity>,
    step: Step,
    at: f64,
    inside: bool,
    how: How,
}

/// What the gate is doing tonight.
#[derive(Resource, Debug, Default)]
pub struct GateWatch {
    /// The bar is across.
    pub barred: bool,
    /// The bar lifted by hand at night, when (world s).
    off_at: Option<f64>,
    /// A guard come to put it back.
    fixer: Option<Entity>,
    call: Option<Call>,
    /// Shut on a hue or an alarm.
    pub lock: Option<Lockdown>,
}

/// The gate shut on a hue or an alarm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lockdown {
    /// Until when (game hours), and why (`hue` or `alarm`).
    pub until_h: f64,
    pub why: &'static str,
    /// The one sent to shut it and keep it, and when (world s).
    pub shutter: Option<Entity>,
    sent_at: f64,
}

impl GateWatch {
    /// Whether someone is at the gate calling, or being let through.
    pub fn calling(&self) -> bool {
        self.call.is_some()
    }

    /// Whether it is shut on a hue or an alarm.
    pub fn locked(&self) -> bool {
        self.lock.is_some()
    }

    fn shutter(&self) -> Option<Entity> {
        self.lock.and_then(|l| l.shutter)
    }
}

/// The night a game hour falls in: from dawn on its day to dawn on the next.
pub fn night_of(total_h: f64) -> i64 {
    ((total_h - OPEN_H) / 24.0).floor() as i64
}

/// The word of `night` (never the same two nights running).
pub fn word_for(night: i64) -> &'static str {
    WORDS[((night.rem_euclid(16) * 7 + 3) % 16) as usize]
}

fn cap(word: &str) -> String {
    let mut c = word.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn now_s(world: &World) -> f64 {
    world.resource::<Time>().elapsed_secs_f64()
}

fn total_h(world: &World) -> f64 {
    engine_rpg::reputation::game_hours(world)
}

fn barred_hours(world: &World) -> bool {
    let hour = world.get_resource::<GameClock>().map_or(12.0, |c| c.hour());
    hour_in(hour, SHUT_H, OPEN_H)
}

/// The gate, if this world has one.
pub fn gate(world: &mut World) -> Option<Gate> {
    let mut q = world.query::<&Gate>();
    q.iter(world).next().copied()
}

fn leaves(world: &mut World) -> Vec<Entity> {
    let mut q = world.query_filtered::<Entity, With<GateLeaf>>();
    q.iter(world).collect()
}

/// Where the guard stands to answer, inside, clear of the leaves' swing.
fn answer_spot(g: &Gate) -> DVec3 {
    g.middle + g.inward.as_dvec3() * 2.4
}

/// Where the guard stands aside with the gate open.
fn aside_spot(g: &Gate) -> DVec3 {
    g.middle + g.inward.as_dvec3() * 2.6 + g.along.as_dvec3() * 1.5
}

/// Which side of the gate `p` is on (m; above 0 inside the yard).
fn side(g: &Gate, p: DVec3) -> f64 {
    g.inward.as_dvec3().dot(p - g.middle)
}

fn hero_at(world: &World, h: Entity) -> Option<DVec3> {
    world.get::<Transform>(h).map(|t| t.translation)
}

/// Nobody (the hero) in the gateway, where the leaves shut.
fn clear(world: &mut World, g: &Gate) -> bool {
    let Some(p) = hero(world).and_then(|h| hero_at(world, h)) else {
        return true;
    };
    side(g, p).abs() > CLEAR_M || g.along.as_dvec3().dot(p - g.middle).abs() > 2.6
}

/// The gate's guards awake by it, nearest first (`also`: one on the gate's errand).
fn guards(world: &mut World, g: &Gate, also: Option<Entity>) -> Vec<(Entity, f64)> {
    let h = hero(world);
    let mut q = world.query::<(Entity, &Transform, &ResidentState)>();
    let mut out: Vec<(Entity, f64)> = q
        .iter(world)
        .filter(|(e, _, s)| Some(*e) != h && (s.activity == Activity::Guard || Some(*e) == also))
        .map(|(e, t, _)| {
            let d = t.translation - g.middle;
            (e, DVec2::new(d.x, d.z).length())
        })
        .filter(|&(_, d)| d <= GUARD_M)
        .collect();
    out.retain(|&(e, _)| {
        crate::bodies::body(world, e).is_none() && !crate::bodies::hidden(world, e)
    });
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out
}

fn near(world: &World, e: Entity, p: DVec3, within: f64) -> bool {
    world.get::<Transform>(e).is_some_and(|t| {
        let d = t.translation - p;
        DVec2::new(d.x, d.z).length() <= within
    })
}

fn errand(world: &mut World, e: Entity, at: DVec3, look: DVec3) {
    let ok = engine::core::registry::call_api(
        world,
        "npc.errand",
        serde_json::json!({"who": e.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [look.x, look.y, look.z], "run": false, "name": "rpg.gate"}),
    )
    .is_ok();
    if !ok && let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(engine_npc::NpcOrder::MoveTo { at });
    }
}

fn errand_off(world: &mut World, e: Entity) {
    if world.get_entity(e).is_err() {
        return;
    }
    let _ = engine::core::registry::call_api(
        world,
        "npc.errand",
        serde_json::json!({"who": e.to_bits(), "off": true}),
    );
    let_go(world, e, None);
}

/// Who says it, by name (the hero by the name they were made with).
fn speaker(world: &World, e: Entity) -> String {
    if world.get::<crate::Hero>(e).is_some() {
        return world
            .get::<engine_rpg::Progress>(e)
            .map(|p| p.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Wren".into());
    }
    name_of(world, e)
}

fn say(world: &mut World, who: Entity, to: Option<Entity>, text: &str, mood: &str) {
    let name = speaker(world, who);
    world.write_message(SpokenLine {
        to,
        mood: mood.into(),
        ..SpokenLine::new(who, name, text)
    });
}

fn story(world: &mut World, kind: &str, actor: Option<Entity>, target: Option<Entity>, item: &str) {
    world.write_message(StoryEvent {
        kind: kind.into(),
        actor,
        target,
        item: item.into(),
        place: crate::halfbell::YARD.into(),
        ..Default::default()
    });
}

fn note(world: &mut World, kind: ToastKind, icon: &str, title: &str, body: &str) {
    // (No UI in a headless world: the toasts need its theme.)
    if world.contains_resource::<engine_ui::Theme>() {
        toast::notify(world, kind, icon, title, body, 5.0);
    }
}

/// The bar across (and the leaves shut and fast) or off; the leaves open or shut.
pub fn set_barred(world: &mut World, barred: bool, open: bool) {
    for e in leaves(world) {
        if let Some(mut p) = world.get_mut::<Portal>(e) {
            p.open = if open { 1.0 } else { 0.0 };
        }
        if let Some(mut h) = world.get_mut::<Hinged>(e) {
            h.locked = barred;
        }
    }
    let bars: Vec<(Entity, GateBar)> = world
        .query::<(Entity, &GateBar)>()
        .iter(world)
        .map(|(e, b)| (e, *b))
        .collect();
    for (e, b) in bars {
        if let Some(mut t) = world.get_mut::<Transform>(e) {
            *t = if barred { b.across } else { b.aside };
        }
    }
    world.resource_mut::<GateWatch>().barred = barred;
}

/// The word of `night` learned by the hero (`how` for the toast). Whether it was news.
pub fn learn(world: &mut World, night: i64, how: &str) -> bool {
    let fresh = world
        .get_resource_or_insert_with(NightWords::default)
        .learn(night);
    let word = word_for(night);
    if fresh {
        let h = hero(world);
        world.write_message(StoryEvent {
            kind: "word_learned".into(),
            actor: h,
            item: word.into(),
            ..Default::default()
        });
    }
    if fresh || how == "read" {
        let body = match how {
            "read" => {
                "Chalked on the slate behind Imke's counter. Halfbell's gate opens to it till dawn."
            }
            _ => "Said low at the barring of Halfbell's gate. It opens to it till dawn.",
        };
        note(
            world,
            ToastKind::Good,
            "scroll",
            &format!("The night's word: {}", cap(word)),
            body,
        );
    }
    fresh
}

/// The hero within earshot of `speaker` hears the word of `night`.
fn overheard(world: &mut World, speaker: Entity, night: i64) {
    let Some(at) = world.get::<Transform>(speaker).map(|t| t.translation) else {
        return;
    };
    if let Some(p) = hero(world).and_then(|h| hero_at(world, h))
        && p.distance(at) <= OVERHEAR_M
    {
        learn(world, night, "overheard");
    }
}

/// The gate barred at nine and opened at dawn; a bar lifted by hand found and put back
/// (`Update`).
fn keep_hours(world: &mut World) {
    let Some(g) = gate(world) else { return };
    let (barred, calling, off_at, fixer, locked) = {
        let w = world.resource::<GateWatch>();
        (w.barred, w.calling(), w.off_at, w.fixer, w.locked())
    };
    if calling || locked {
        return;
    }
    if !barred_hours(world) {
        // Dawn: Imke has the bar off and the leaves back.
        if let Some(f) = fixer {
            errand_off(world, f);
        }
        {
            let mut w = world.resource_mut::<GateWatch>();
            w.off_at = None;
            w.fixer = None;
        }
        if barred {
            set_barred(world, false, true);
            story(world, "gate_open", None, None, "dawn");
        }
        return;
    }
    if barred {
        return;
    }
    let gs = guards(world, &g, fixer);
    let Some(&(a, _)) = gs.first() else { return };
    match off_at {
        // Nine: a guard bars it and says the night's word to the other.
        None => {
            if !clear(world, &g) {
                return;
            }
            set_barred(world, true, false);
            let hours = total_h(world);
            let night = night_of(hours);
            let word = word_for(night);
            let hour = world
                .get_resource::<GameClock>()
                .map_or(SHUT_H, |c| c.hour());
            if (hour - SHUT_H).rem_euclid(24.0) <= SAY_WORD_FOR_H {
                let other = gs.get(1).map(|x| x.0);
                say(
                    world,
                    a,
                    other,
                    &format!("Barred. Word tonight's {word}."),
                    "whisper",
                );
                overheard(world, a, night);
            }
            story(world, "gate_barred", Some(a), None, word);
        }
        // Lifted by hand: found, and put back.
        Some(at) => {
            let now = now_s(world);
            match fixer {
                None => {
                    if now - at < FOUND_OFF_S {
                        return;
                    }
                    let look = g.middle - g.inward.as_dvec3() * 3.0 + DVec3::Y * 1.5;
                    errand(world, a, answer_spot(&g), look);
                    say(world, a, None, "Who's had the bar off this gate?", "");
                    crate::watch::watchful(world, a, "trace");
                    world.resource_mut::<GateWatch>().fixer = Some(a);
                    story(world, "gate_found_open", Some(a), None, "");
                }
                Some(f) => {
                    let there = near(world, f, answer_spot(&g), 1.2)
                        || now - at > FOUND_OFF_S + f64::from(ARRIVE_S);
                    if there && clear(world, &g) {
                        set_barred(world, true, false);
                        errand_off(world, f);
                        let mut w = world.resource_mut::<GateWatch>();
                        w.off_at = None;
                        w.fixer = None;
                    }
                }
            }
        }
    }
}

/// The prompts on, off and worded as the gate and the hero stand (`Update`).
fn offer(world: &mut World) {
    let Some(g) = gate(world) else { return };
    let Some(p) = hero(world).and_then(|h| hero_at(world, h)) else {
        return;
    };
    let (barred, calling, shutter) = {
        let w = world.resource::<GateWatch>();
        (w.barred, w.calling(), w.shutter())
    };
    let s = side(&g, p);
    let prompts: Vec<(Entity, GatePrompt)> = world
        .query::<(Entity, &GatePrompt)>()
        .iter(world)
        .map(|(e, pr)| (e, *pr))
        .collect();
    for (e, pr) in prompts {
        let (on, verb) = if pr.inside {
            let on = barred && !calling && s > 0.3;
            let verb = if on && guards(world, &g, shutter).is_empty() {
                "Lift the bar"
            } else {
                "Ask to be let out"
            };
            (on, verb)
        } else {
            (barred && !calling && s < -0.3, "Call at the gate")
        };
        if let Some(mut i) = world.get_mut::<Interactable>(e) {
            if i.enabled != on {
                i.enabled = on;
            }
            if i.verb != verb {
                i.verb = verb.into();
            }
        }
    }
}

/// E at the gate's prompts, and at the slate (`Update`).
fn use_gate(world: &mut World, mut seen: Local<MessageCursor<Interact>>) {
    let uses: Vec<Interact> = match world.get_resource::<Messages<Interact>>() {
        Some(m) => seen.read(m).copied().collect(),
        None => return,
    };
    for u in uses {
        if world.get::<WordSlate>(u.target).is_some() {
            let night = night_of(total_h(world));
            learn(world, night, "read");
            continue;
        }
        if let Some(pr) = world.get::<GatePrompt>(u.target).copied() {
            call(world, pr.inside);
        }
    }
}

/// The hero calls the gate barred (from outside), or asks to be let out (from inside): a guard
/// comes. From inside with no guard awake near, the bar comes off by hand. Whether anything
/// happened.
pub fn call(world: &mut World, inside: bool) -> bool {
    let Some(g) = gate(world) else { return false };
    let Some(h) = hero(world) else { return false };
    let (shutter, why) = {
        let w = world.resource::<GateWatch>();
        if !w.barred || w.call.is_some() {
            return false;
        }
        (w.shutter(), w.lock.map(|l| l.why))
    };
    let gs = guards(world, &g, shutter);
    let guard = shutter.or(gs.first().map(|x| x.0));
    if let (Some(why), Some(a)) = (why, guard) {
        // Shut on the hue: nobody through, whatever word they have.
        let (line, mood) = if inside {
            ("Open up, will you? I'm going out.", "")
        } else {
            ("Hallo, the gate!", "shout")
        };
        say(world, h, Some(a), line, mood);
        let no = if why == "hue" {
            "Nobody through. There's a hue out, and the gate stays shut till the watch says."
        } else {
            "Nobody through. The alarm's up, and the gate stays shut till it's down."
        };
        say(world, a, Some(h), no, "");
        story(world, "gate_refused", Some(h), Some(a), why);
        return true;
    }
    if inside && guard.is_none() {
        set_barred(world, false, false);
        world.resource_mut::<GateWatch>().off_at = Some(now_s(world));
        story(world, "gate_unbarred", Some(h), None, "");
        return true;
    }
    let (line, mood) = if inside {
        ("Open up, will you? I'm going out.", "")
    } else {
        ("Hallo, the gate!", "shout")
    };
    say(world, h, guard, line, mood);
    if let Some(a) = guard {
        let look = if inside {
            hero_at(world, h).unwrap_or(g.middle) + DVec3::Y * 1.5
        } else {
            g.middle - g.inward.as_dvec3() * 3.0 + DVec3::Y * 1.5
        };
        errand(world, a, answer_spot(&g), look);
    }
    world.resource_mut::<GateWatch>().call = Some(Call {
        guard,
        step: Step::Coming,
        at: now_s(world),
        inside,
        how: if inside { How::Out } else { How::Nothing },
    });
    story(
        world,
        "gate_called",
        Some(h),
        guard,
        if inside { "out" } else { "in" },
    );
    true
}

/// The best the hero has to answer the gate with, and the words.
pub fn answer(world: &World, h: Entity) -> (How, String) {
    let night = night_of(total_h(world));
    let words = world.get_resource::<NightWords>();
    if words.is_some_and(|w| w.knows(night)) {
        return (How::Word, format!("{}.", cap(word_for(night))));
    }
    if world
        .get::<Belongings>(h)
        .is_some_and(|b| b.count(TOKEN) > 0)
    {
        return (How::Token, "Dunmore's token. I'm with the carts.".into());
    }
    match world.get::<Disguised>(h).map(|d| d.what.as_str()) {
        Some("seal") => return (How::Seal, "Open, in the name of the Seal.".into()),
        Some("watch" | "guard") => return (How::Coat, "The watch. Open up.".into()),
        _ => {}
    }
    if let Some(n) = words.and_then(|w| w.stale(night)) {
        return (How::StaleWord, format!("{}.", cap(word_for(n))));
    }
    (How::Nothing, "A traveller, off the road. Let me in.".into())
}

/// Whether the guard `a` opens to the hero's answer, and its words.
fn verdict(world: &mut World, h: Entity, a: Entity, how: How) -> (bool, &'static str) {
    match how {
        How::Word => (true, "That's the word. In you come, quick."),
        How::Token => (true, "Imke's token. Right you are, in you come."),
        How::Seal => (
            true,
            "The Seal, at this hour? Open up for the Warden, then.",
        ),
        How::Out => (
            true,
            "Out, at this hour? Your neck, not mine. Mind the road.",
        ),
        How::Coat => {
            let (what, q) = world
                .get::<Disguised>(h)
                .map_or((String::new(), 0.0), |d| (d.what.clone(), d.quality));
            if q >= COAT_PASSES {
                (
                    true,
                    "Don't know your face. New at the Ridge post? Go on, quick.",
                )
            } else {
                // Seen through: NPC AI's villager knows the face (`seen_through`), and the
                // story hears it as NPC AI's own word (`unmasked`: in the watch's colours,
                // impersonating the watch).
                for kind in ["seen_through", "unmasked"] {
                    world.write_message(StoryEvent {
                        kind: kind.into(),
                        actor: Some(h),
                        target: Some(a),
                        item: what.clone(),
                        place: crate::halfbell::YARD.into(),
                        ..Default::default()
                    });
                }
                (
                    false,
                    "You're no watchman I know. Wait for dawn, and be glad I don't send for the watch.",
                )
            }
        }
        How::StaleWord => {
            crate::watch::watchful(world, a, "trace");
            (false, "That was last night's word. Who are you?")
        }
        How::Nothing => (
            false,
            "Gate's shut till dawn. Sleep under the wall, or try the village.",
        ),
    }
}

fn end_call(world: &mut World, c: &Call) {
    if let Some(a) = c.guard {
        errand_off(world, a);
    }
    world.resource_mut::<GateWatch>().call = None;
}

/// The call at the gate, step by step (`Update`).
fn run_call(world: &mut World) {
    let Some(mut c) = world.resource::<GateWatch>().call else {
        return;
    };
    let (Some(g), Some(h)) = (gate(world), hero(world)) else {
        end_call(world, &c);
        return;
    };
    let Some(p) = hero_at(world, h) else { return };
    let now = now_s(world);
    let t = (now - c.at) as f32;
    let s = side(&g, p);
    let away = DVec2::new(p.x - g.middle.x, p.z - g.middle.z).length() > AWAY_M;
    if let Some(a) = c.guard
        && (world.get_entity(a).is_err() || crate::bodies::body(world, a).is_some())
    {
        // The guard gone or down: the gate stays as it is.
        world.resource_mut::<GateWatch>().call = None;
        return;
    }
    match c.step {
        Step::Coming => {
            if away {
                end_call(world, &c);
                return;
            }
            let Some(a) = c.guard else {
                if t >= 3.0 {
                    note(world, ToastKind::Info, "ui_info", "No one answers", "");
                    end_call(world, &c);
                }
                return;
            };
            if near(world, a, answer_spot(&g), 1.0) || t >= ARRIVE_S {
                let line = if c.inside {
                    "Going out? At this hour?"
                } else {
                    "Gate's barred till dawn. Who's there?"
                };
                say(world, a, Some(h), line, "");
                c.step = Step::Asked;
                c.at = now;
            }
        }
        Step::Asked => {
            if away {
                end_call(world, &c);
                return;
            }
            if t >= ASK_S {
                let (how, line) = if c.inside {
                    (How::Out, "I've business on the road.".to_string())
                } else {
                    answer(world, h)
                };
                c.how = how;
                say(world, h, c.guard, &line, "");
                c.step = Step::Answered;
                c.at = now;
            }
        }
        Step::Answered => {
            if t >= VERDICT_S
                && let Some(a) = c.guard
            {
                let (open, line) = verdict(world, h, a, c.how);
                say(world, a, Some(h), line, "");
                if open {
                    set_barred(world, false, true);
                    errand(world, a, aside_spot(&g), g.middle + DVec3::Y * 1.5);
                    story(world, "gate_opened", Some(h), Some(a), c.how.word());
                    c.step = Step::Open;
                } else {
                    story(world, "gate_refused", Some(h), Some(a), c.how.word());
                    c.step = Step::Done;
                }
                c.at = now;
            }
        }
        Step::Open => {
            let through = if c.inside {
                s <= -THROUGH_M
            } else {
                s >= THROUGH_M
            };
            if ((through && t >= 2.0) || away || t >= HELD_S) && clear(world, &g) {
                set_barred(world, true, false);
                if let Some(a) = c.guard {
                    say(world, a, None, "Barred again.", "");
                }
                end_call(world, &c);
                return;
            }
        }
        Step::Done => {
            if t >= 1.5 {
                end_call(world, &c);
                return;
            }
        }
    }
    world.resource_mut::<GateWatch>().call = Some(c);
}

/// Shuts the gate on a hue after the hero or an alarm near, keeps it, and opens it after
/// (`Update`, before [`keep_hours`]).
fn lock_down(world: &mut World, mut seen: Local<MessageCursor<StoryEvent>>) {
    let evs: Vec<StoryEvent> = match world.get_resource::<Messages<StoryEvent>>() {
        Some(m) => seen.read(m).cloned().collect(),
        None => return,
    };
    let Some(g) = gate(world) else { return };
    let now_h = total_h(world);
    let near_gate = |p: DVec3| DVec2::new(p.x - g.middle.x, p.z - g.middle.z).length() <= LOCK_M;
    let mut raise: Option<(f64, &'static str)> = None;
    // An alarm raised near: a horn blown, a bell rung.
    for ev in &evs {
        if matches!(ev.kind.as_str(), "alarm_raised" | "bell_rung")
            && ev
                .actor
                .and_then(|a| world.get::<Transform>(a))
                .is_some_and(|t| near_gate(t.translation))
        {
            raise = Some((now_h + ALARM_LOCK_H, "alarm"));
        }
    }
    // A hue after the hero, at Halfbell or near it.
    let hue = hero(world).is_some_and(|h| {
        world
            .get_resource::<engine_npc::law::Crimes>()
            .and_then(|c| c.hue(h))
            .is_some_and(|x| {
                x.place.starts_with(crate::halfbell::HALFBELL_NAME) || near_gate(x.last_seen.0)
            })
    });
    if hue {
        let until = now_h + HUE_LOCK_H;
        raise = Some(raise.map_or((until, "hue"), |(u, _)| (u.max(until), "hue")));
    }
    let lock = world.resource::<GateWatch>().lock;
    match (lock, raise) {
        (None, None) => return,
        (Some(l), Some((until, why))) => {
            let why = if l.why == "hue" { "hue" } else { why };
            world.resource_mut::<GateWatch>().lock = Some(Lockdown {
                until_h: l.until_h.max(until),
                why,
                ..l
            });
        }
        (None, Some((until, why))) => {
            // A call in hand is over: the gate is the hue's now.
            if let Some(c) = world.resource::<GateWatch>().call {
                end_call(world, &c);
            }
            world.resource_mut::<GateWatch>().lock = Some(Lockdown {
                until_h: until,
                why,
                shutter: None,
                sent_at: now_s(world),
            });
        }
        (Some(l), None) if now_h >= l.until_h => {
            // Over: by day it opens again; at night it stays barred as it would be.
            let reopen = !barred_hours(world) && world.resource::<GateWatch>().barred;
            if let Some(s) = l.shutter {
                errand_off(world, s);
                if reopen {
                    say(world, s, None, "All clear. Open her up.", "");
                }
            }
            world.resource_mut::<GateWatch>().lock = None;
            if reopen {
                set_barred(world, false, true);
                story(world, "gate_open", l.shutter, None, "all_clear");
            }
            return;
        }
        (Some(_), None) => {}
    }
    let Some(mut l) = world.resource::<GateWatch>().lock else {
        return;
    };
    let up = l.shutter.is_some_and(|s| {
        world.get_entity(s).is_ok()
            && crate::bodies::body(world, s).is_none()
            && !crate::bodies::hidden(world, s)
    });
    if !up {
        l.shutter = None;
    }
    let barred = world.resource::<GateWatch>().barred;
    let now = now_s(world);
    match l.shutter {
        None => {
            if let Some(s) = shutter_for(world, &g) {
                let look = g.middle - g.inward.as_dvec3() * 3.0 + DVec3::Y * 1.5;
                errand_run(world, s, answer_spot(&g), look);
                if !barred {
                    let line = if l.why == "hue" {
                        "Shut the gate! Nobody out!"
                    } else {
                        "Shut the gate!"
                    };
                    say(world, s, None, line, "shout");
                    story(world, "gate_shutting", Some(s), None, l.why);
                }
                l.shutter = Some(s);
                l.sent_at = now;
            }
        }
        Some(s) => {
            let there =
                near(world, s, answer_spot(&g), SHUT_REACH_M) || (now - l.sent_at) as f32 >= SHUT_S;
            if !barred && there && clear(world, &g) {
                set_barred(world, true, false);
                say(
                    world,
                    s,
                    None,
                    "Gate's shut. Nobody in or out till the watch says.",
                    "",
                );
                story(world, "gate_shut", Some(s), None, l.why);
            }
        }
    }
    world.resource_mut::<GateWatch>().lock = Some(l);
}

/// Who of Halfbell runs to shut the gate: the first of [`SHUTTERS`] up and about near it, else
/// a guard by it.
fn shutter_for(world: &mut World, g: &Gate) -> Option<Entity> {
    let h = hero(world);
    let folk: Vec<(Entity, String)> = world
        .query::<(Entity, &Transform, &ResidentState, &crate::people::Person)>()
        .iter(world)
        .filter(|(e, t, s, _)| {
            let d = t.translation - g.middle;
            Some(*e) != h
                && s.activity != Activity::Sleep
                && DVec2::new(d.x, d.z).length() <= SHUTTER_M
        })
        .map(|(e, _, _, p)| (e, p.id.clone()))
        .collect();
    for id in SHUTTERS {
        if let Some(&(e, _)) = folk.iter().find(|x| x.1 == id)
            && crate::bodies::body(world, e).is_none()
            && !crate::bodies::hidden(world, e)
        {
            return Some(e);
        }
    }
    guards(world, g, None).first().map(|x| x.0)
}

/// [`errand`], running.
fn errand_run(world: &mut World, e: Entity, at: DVec3, look: DVec3) {
    let ok = engine::core::registry::call_api(
        world,
        "npc.errand",
        serde_json::json!({"who": e.to_bits(), "task": "go_to", "at": [at.x, at.y, at.z],
               "facing": [look.x, look.y, look.z], "run": true, "name": "rpg.gate"}),
    )
    .is_ok();
    if !ok && let Some(mut b) = world.get_mut::<NpcBrain>(e) {
        b.order = Some(engine_npc::NpcOrder::MoveTo { at });
    }
}

/// Hangs the gate in Halfbell's west wall: two leaves just inside the piers, hinged at them and
/// meeting in the middle of the opening (`x`: the leaves' line in the frame, the opening either
/// side of z 0, the yard toward +x), the bar and its staples, the gate and its prompts. Open,
/// as by day.
pub fn build(b: &mut Builder, x: f64) {
    let half = Vec2::from_array(LEAF_HALF);
    // Each leaf hinged at its pier (a door's hinge is on its left seen from its front): the
    // south one fronting the road, swung back into the yard; the north one fronting the yard.
    for (k, (z, yaw, swing)) in [(-1.1, -90.0f32, -172.0f32), (1.1, 90.0, 172.0)]
        .into_iter()
        .enumerate()
    {
        let (e, t) = b.portal(
            LEAVES[k],
            [x, f64::from(LEAF_HALF[1]), z],
            yaw,
            false,
            LEAF_HALF,
            PortalKind::Door,
            1.0,
            ("", ""),
        );
        b.c.entity(e).insert(GateLeaf);
        crate::doors::hang(b.c, e, &t, half, swing, timber(), true);
    }
    // The bar: across the leaves at night, its ends in iron staples on the piers; by day on
    // the ground along the wall.
    let across = Transform::from_translation(b.p(x + 0.14, 1.25, 0.0)).with_rotation(b.turn());
    let aside = Transform::from_translation(b.p(x + 0.45, 0.08, -7.2)).with_rotation(b.turn());
    let bar = prop(
        b.c,
        BAR,
        aside,
        Shape::Cuboid {
            size: [0.12, 0.16, 5.0],
        },
        timber(),
    );
    b.c.entity(bar)
        .insert((GateBar { across, aside }, GlobalTransform::from(aside)));
    let iron = crate::lamps::iron();
    for s in [-1.0, 1.0] {
        let z = s * 2.42;
        b.deco(
            "halfbell gate staple",
            [x + 0.02, 1.15, z - 0.05],
            [x + 0.24, 1.18, z + 0.05],
            iron,
        );
        b.deco(
            "halfbell gate staple",
            [x + 0.21, 1.15, z - 0.05],
            [x + 0.24, 1.38, z + 0.05],
            iron,
        );
    }
    let middle = b.p(x, 0.0, 0.0);
    let (inward, along) = (b.dir(Vec3::X), b.dir(Vec3::Z));
    b.c.spawn((
        Name::new("halfbell gate"),
        Transform::from_translation(middle),
        Gate {
            middle,
            inward,
            along,
        },
    ));
    for (inside, dx) in [(false, -1.3), (true, 1.0)] {
        let t = Transform::from_translation(b.p(x + dx, 1.2, 0.0));
        b.c.spawn((
            Name::new(if inside {
                "halfbell gate inside"
            } else {
                "halfbell gate outside"
            }),
            t,
            GlobalTransform::from(t),
            GatePrompt { inside },
            Interactable {
                verb: if inside {
                    "Ask to be let out"
                } else {
                    "Call at the gate"
                }
                .into(),
                reach_m: CALL_REACH_M,
                enabled: false,
                ..Default::default()
            },
        ));
    }
}

/// The slate on the wall behind Imke's counter (`at`: its middle in the frame, on a wall
/// facing −z), a line of chalk on it.
pub fn slate(b: &mut Builder, at: [f64; 3]) {
    let t = Transform::from_translation(b.p(at[0], at[1], at[2])).with_rotation(b.turn());
    let e = prop(
        b.c,
        SLATE,
        t,
        Shape::Cuboid {
            size: [0.44, 0.32, 0.025],
        },
        StandardMaterial::hex(0x2b2f33).with_roughness(0.75),
    );
    b.c.entity(e).insert((
        WordSlate,
        GlobalTransform::from(t),
        Interactable {
            verb: "Read the slate".into(),
            reach_m: 1.7,
            ..Default::default()
        },
    ));
    // Its frame and the word chalked on it.
    b.deco(
        "halfbell word slate frame",
        [at[0] - 0.25, at[1] - 0.18, at[2] - 0.005],
        [at[0] + 0.25, at[1] + 0.18, at[2] + 0.012],
        timber(),
    );
    let chalk = StandardMaterial::hex(0xd8d4c8).with_roughness(0.95);
    b.deco(
        "halfbell word slate chalk",
        [at[0] - 0.13, at[1] - 0.015, at[2] - 0.016],
        [at[0] + 0.11, at[1] + 0.012, at[2] - 0.013],
        chalk,
    );
    b.deco(
        "halfbell word slate chalk",
        [at[0] - 0.13, at[1] + 0.07, at[2] - 0.016],
        [at[0] - 0.02, at[1] + 0.085, at[2] - 0.013],
        chalk,
    );
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<NightWords>()
        .init_resource::<GateWatch>()
        .save_resource::<NightWords>()
        .add_systems(
            Update,
            (lock_down, keep_hours, offer, use_gate, run_call).chain(),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::core::time::TimeSource;

    #[derive(Resource, Default)]
    struct Heard(Vec<(String, String)>);

    fn record(mut evs: MessageReader<StoryEvent>, mut heard: ResMut<Heard>) {
        for e in evs.read() {
            heard.0.push((e.kind.clone(), e.item.clone()));
        }
    }

    fn app(hour: f64) -> App {
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.world
            .resource_mut::<Time>()
            .set_source(TimeSource::Manual {
                step_secs: 1.0 / 20.0,
            });
        app.add_plugins((engine::input::InputPlugin, engine::world::WorldPlugin));
        app.init_resource::<Heard>();
        register(&mut app);
        app.add_systems(Update, record);
        app.world.insert_resource(GameClock {
            timescale: 0.0,
            ..GameClock::at(3, hour)
        });
        let mut queue = bevy_ecs::world::CommandQueue::default();
        {
            let mut commands = Commands::new(&mut queue, &app.world);
            let mut b = Builder::at(&mut commands, DVec3::ZERO);
            build(&mut b, 0.0);
        }
        queue.apply(&mut app.world);
        app
    }

    fn set_hour(app: &mut App, day: u64, hour: f64) {
        let mut c = app.world.resource_mut::<GameClock>();
        *c = GameClock {
            timescale: 0.0,
            ..GameClock::at(day, hour)
        };
    }

    fn guard(app: &mut App, name: &str, p: DVec3) -> Entity {
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_translation(p),
                {
                    let mut s = ResidentState::default();
                    s.activity = Activity::Guard;
                    s
                },
                crate::people::Person {
                    id: name.to_lowercase(),
                },
            ))
            .id()
    }

    fn hero_to(app: &mut App, h: Entity, p: DVec3) {
        app.world.get_mut::<Transform>(h).unwrap().translation = p + DVec3::Y * 0.95;
    }

    fn open(app: &mut App) -> Vec<f32> {
        let ls = leaves(&mut app.world);
        ls.iter()
            .map(|&e| app.world.get::<Portal>(e).unwrap().open)
            .collect()
    }

    fn barred(app: &App) -> bool {
        app.world.resource::<GateWatch>().barred
    }

    fn heard(app: &App, kind: &str) -> Option<String> {
        app.world
            .resource::<Heard>()
            .0
            .iter()
            .rev()
            .find(|(k, _)| k == kind)
            .map(|(_, i)| i.clone())
    }

    /// Calls at the gate and lets the call run its course (the guard already at the spot).
    fn call_through(app: &mut App, inside: bool) {
        assert!(call(&mut app.world, inside), "the call starts");
        app.update_n(((ASK_S + VERDICT_S) * 20.0) as usize + 10);
    }

    fn hue(h: Entity, at: DVec3) -> engine_npc::law::HueAndCry {
        engine_npc::law::HueAndCry {
            culprit: h,
            crime: engine_npc::law::Crime::Theft,
            place: crate::halfbell::YARD.into(),
            began: 0.0,
            last_seen: (at, 0.0),
            shouts: Vec::new(),
            fetching: None,
            accosted: false,
            resisted: false,
            sanctuary: false,
            search: Vec::new(),
            rings: 0,
        }
    }

    /// A hue after the hero at Halfbell by day: a hand runs to the gate and shuts and bars it,
    /// nobody is let through whatever word they have, and a quarter hour after the hue is over
    /// it opens again. An alarm raised near shuts it too; one far off doesn't.
    #[test]
    fn the_gate_shuts_on_a_hue_and_cry() {
        let mut app = app(16.0);
        app.init_resource::<engine_npc::law::Crimes>();
        let g = gate(&mut app.world).unwrap();
        let pim = app
            .world
            .spawn((
                Name::new("Pim Hale"),
                Transform::from_translation(answer_spot(&g)),
                {
                    let mut s = ResidentState::default();
                    s.activity = Activity::Work;
                    s
                },
                crate::people::Person { id: "pim".into() },
            ))
            .id();
        let h = app.world.spawn((crate::Hero, Transform::default())).id();
        let inside = g.middle + g.inward.as_dvec3() * 6.0;
        hero_to(&mut app, h, inside);
        app.update_n(2);
        assert!(!barred(&app), "open by day");
        app.world
            .resource_mut::<engine_npc::law::Crimes>()
            .hues
            .push(hue(h, inside));
        app.update_n(3);
        assert_eq!(heard(&app, "gate_shut").as_deref(), Some("hue"));
        assert!(barred(&app), "the hand shuts and bars it");
        assert_eq!(open(&mut app), vec![0.0, 0.0]);
        assert_eq!(
            app.world
                .resource::<GateWatch>()
                .lock
                .and_then(|l| l.shutter),
            Some(pim)
        );
        // Nobody through, the word or not.
        app.world
            .resource_mut::<NightWords>()
            .learn(night_of(3.0 * 24.0 + 16.0));
        assert!(call(&mut app.world, true));
        app.update_n(2);
        assert!(barred(&app));
        assert_eq!(heard(&app, "gate_refused").as_deref(), Some("hue"));
        // The hue over: not at once, but a quarter hour on, open again.
        app.world
            .resource_mut::<engine_npc::law::Crimes>()
            .hues
            .clear();
        app.update_n(2);
        assert!(barred(&app), "not at once");
        set_hour(&mut app, 3, 16.0 + HUE_LOCK_H + 0.05);
        app.update_n(2);
        assert!(!barred(&app));
        assert_eq!(heard(&app, "gate_open").as_deref(), Some("all_clear"));
        assert_eq!(open(&mut app), vec![1.0, 1.0]);
        // A horn blown far off: nothing; near the gate: shut.
        for (at, shut) in [
            (DVec3::X * 200.0, false),
            (g.inward.as_dvec3() * 10.0, true),
        ] {
            let blower = app
                .world
                .spawn(Transform::from_translation(g.middle + at))
                .id();
            app.world.write_message(StoryEvent {
                kind: "alarm_raised".into(),
                actor: Some(blower),
                item: "horn".into(),
                ..Default::default()
            });
            app.update_n(3);
            assert_eq!(barred(&app), shut);
        }
        assert_eq!(heard(&app, "gate_shut").as_deref(), Some("alarm"));
    }

    #[test]
    fn the_word_changes_each_night_at_dawn() {
        assert_eq!(night_of(3.0 * 24.0 + 23.0), 3);
        assert_eq!(
            night_of(4.0 * 24.0 + 3.0),
            3,
            "after midnight: the same night"
        );
        assert_eq!(night_of(4.0 * 24.0 + 6.5), 4, "from dawn, the next");
        assert_eq!(
            night_of(4.0 * 24.0 + 12.0),
            4,
            "the day's word is tonight's"
        );
        let all: std::collections::HashSet<&str> = (0..16).map(word_for).collect();
        assert_eq!(all.len(), WORDS.len(), "every word comes round");
        assert!((0..40).all(|n| word_for(n) != word_for(n + 1)));
        let mut w = NightWords::default();
        assert!(w.learn(3) && !w.learn(3));
        assert!(w.knows(3) && !w.knows(4));
        assert_eq!(w.stale(5), Some(3));
        assert_eq!(w.stale(3), None);
    }

    /// At nine a guard by the gate shuts and bars it and says the word, heard by the hero
    /// outside within earshot; at dawn it opens. With no guard about it stays open.
    #[test]
    fn the_gate_is_barred_at_nine_and_the_word_overheard() {
        let mut app = app(20.5);
        let g = gate(&mut app.world).unwrap();
        let h = app.world.spawn((crate::Hero, Transform::default())).id();
        hero_to(&mut app, h, g.middle - g.inward.as_dvec3() * 3.0);
        app.update();
        assert!(!barred(&app));
        assert_eq!(open(&mut app), vec![1.0, 1.0]);
        // Nine, and nobody by the gate: open still.
        set_hour(&mut app, 3, 21.1);
        app.update_n(3);
        assert!(!barred(&app), "no guard to bar it");
        guard(
            &mut app,
            "Vessa Thorn",
            g.middle + g.inward.as_dvec3() * 1.0 + g.along.as_dvec3() * 3.0,
        );
        guard(
            &mut app,
            "Hob Garrow",
            g.middle + g.inward.as_dvec3() * 1.0 - g.along.as_dvec3() * 3.0,
        );
        app.update_n(2);
        assert!(barred(&app), "a guard bars it");
        assert_eq!(open(&mut app), vec![0.0, 0.0]);
        for e in leaves(&mut app.world) {
            assert!(app.world.get::<Hinged>(e).unwrap().locked);
        }
        let night = night_of(3.0 * 24.0 + 21.1);
        assert!(app.world.resource::<NightWords>().knows(night), "overheard");
        assert_eq!(
            heard(&app, "word_learned").as_deref(),
            Some(word_for(night))
        );
        // Dawn: open again.
        set_hour(&mut app, 4, 6.2);
        app.update_n(2);
        assert!(!barred(&app));
        assert_eq!(open(&mut app), vec![1.0, 1.0]);
        // The next night, the hero far off: barred, the word not heard.
        hero_to(&mut app, h, g.middle - g.inward.as_dvec3() * 30.0);
        set_hour(&mut app, 4, 21.05);
        app.update_n(2);
        assert!(barred(&app));
        assert!(!app.world.resource::<NightWords>().knows(night + 1));
    }

    /// Calling at the gate: nothing gets "wait for dawn"; last night's word gets a refusal and
    /// a watchful guard; tonight's word, the token and a good coat open it, and it is shut and
    /// barred behind the hero once through; a poor coat is seen through.
    #[test]
    fn the_gate_opens_to_the_word_the_token_or_a_good_coat() {
        // (Late enough that the barring says no word to overhear.)
        let mut app = app(23.0);
        let g = gate(&mut app.world).unwrap();
        let a = guard(&mut app, "Hob Garrow", answer_spot(&g));
        let h = app.world.spawn((crate::Hero, Transform::default())).id();
        let outside = g.middle - g.inward.as_dvec3() * 1.8;
        hero_to(&mut app, h, outside);
        app.update_n(2);
        assert!(barred(&app));
        let night = night_of(3.0 * 24.0 + 23.0);
        assert!(!app.world.resource::<NightWords>().knows(night));
        // Nothing to say for oneself.
        call_through(&mut app, false);
        assert!(barred(&app));
        assert_eq!(heard(&app, "gate_refused").as_deref(), Some("nothing"));
        app.update_n(40);
        // Last night's word.
        app.world.resource_mut::<NightWords>().learn(night - 1);
        call_through(&mut app, false);
        assert!(barred(&app));
        assert_eq!(heard(&app, "gate_refused").as_deref(), Some("stale_word"));
        assert!(crate::watch::is_watchful(&app.world, a), "a watchful guard");
        app.update_n(40);
        // Tonight's: open, and barred behind once through.
        app.world.resource_mut::<NightWords>().learn(night);
        call_through(&mut app, false);
        assert!(!barred(&app), "open to the word");
        assert_eq!(open(&mut app), vec![1.0, 1.0]);
        assert_eq!(heard(&app, "gate_opened").as_deref(), Some("word"));
        hero_to(&mut app, h, g.middle + g.inward.as_dvec3() * 4.0);
        app.update_n(50);
        assert!(barred(&app), "barred again behind them");
        assert!(!app.world.resource::<GateWatch>().calling());
        // Out again: the guard lets them out.
        call_through(&mut app, true);
        assert!(!barred(&app));
        assert_eq!(heard(&app, "gate_opened").as_deref(), Some("out"));
        hero_to(&mut app, h, outside - g.inward.as_dvec3() * 2.0);
        app.update_n(50);
        assert!(barred(&app));
        hero_to(&mut app, h, outside);
        // A new night (the word not known): Imke's token.
        app.world.resource_mut::<NightWords>().known.clear();
        app.world.entity_mut(h).insert(Belongings {
            stacks: vec![engine_rpg::Stack {
                item: TOKEN.into(),
                count: 1,
                ..Default::default()
            }],
            ..Default::default()
        });
        call_through(&mut app, false);
        assert_eq!(heard(&app, "gate_opened").as_deref(), Some("token"));
        app.update_n((HELD_S * 20.0) as usize + 10);
        assert!(barred(&app), "held open only so long");
        app.world.entity_mut(h).remove::<Belongings>();
        // A watch coat: poor, seen through; good, let by.
        let coat = |q: f32| Disguised {
            item: "watch_coat".into(),
            what: "watch".into(),
            quality: q,
            worn_s: 0.0,
            seen_through: false,
            sought: false,
        };
        app.world.entity_mut(h).insert(coat(0.45));
        call_through(&mut app, false);
        assert!(barred(&app));
        assert_eq!(heard(&app, "gate_refused").as_deref(), Some("coat"));
        assert_eq!(heard(&app, "unmasked").as_deref(), Some("watch"));
        app.update_n(40);
        app.world.entity_mut(h).insert(coat(0.7));
        call_through(&mut app, false);
        assert!(!barred(&app));
        assert_eq!(heard(&app, "gate_opened").as_deref(), Some("coat"));
    }

    /// From inside with no guard near, the bar comes off by hand; a guard back by the gate
    /// finds it, puts it back and is watchful.
    #[test]
    fn a_bar_lifted_by_hand_is_found_and_put_back() {
        let mut app = app(23.0);
        let g = gate(&mut app.world).unwrap();
        let a = guard(&mut app, "Vessa Thorn", answer_spot(&g));
        let h = app.world.spawn((crate::Hero, Transform::default())).id();
        hero_to(&mut app, h, g.middle + g.inward.as_dvec3() * 1.6);
        app.update_n(2);
        assert!(barred(&app));
        // Off down the yard.
        app.world.get_mut::<Transform>(a).unwrap().translation =
            g.middle + g.inward.as_dvec3() * 40.0;
        assert!(call(&mut app.world, true), "the bar lifted");
        app.update();
        assert!(!barred(&app));
        assert_eq!(heard(&app, "gate_unbarred").as_deref(), Some(""));
        app.update_n(20);
        assert!(!barred(&app), "nobody about to find it");
        // Back by the gate: found, put back.
        app.world.get_mut::<Transform>(a).unwrap().translation = answer_spot(&g);
        hero_to(&mut app, h, g.middle + g.inward.as_dvec3() * 6.0);
        app.update_n((FOUND_OFF_S * 20.0) as usize + 10);
        assert!(heard(&app, "gate_found_open").is_some());
        assert!(barred(&app), "barred again");
        assert!(crate::watch::is_watchful(&app.world, a), "and watchful");
    }
}
