//! Companions and followers (G10, wiki play/companions.md): who travels with the player, what
//! it costs, and what they think of what the player does. How they walk, keep up, fight and
//! leave is NPC AI's (`engine_npc::companion`); the game hands each join, order and change of
//! approval across.
//!
//! * **Who can come.** A person the game marks [`Hireable`] (from their record): a follower
//!   for a wage a day, or one of the story's companions for nothing. One at a time, two at
//!   Presence 7, three at Presence 10 ([`room_for`]).
//! * **Wages** (Mount & Blade's rule, by the game day): a follower is paid in advance by the
//!   day. When the paid days run out they say so (`Due`); unpaid a day after, they go home.
//! * **Approval** (Baldur's Gate 3, Dragon Age: Inquisition): each likes and dislikes a few
//!   deeds ([`DEEDS`]); a deed done where they can see it ([`SEE_M`]) moves approval at once and
//!   says so (`Approval`: "Vessa Thorn disapproves: theft"). −100..100 in five tiers
//!   ([`tier`]). The game passes each change to NPC AI, whose warnings and parting at −50 stay
//!   theirs; when they say a member left (`companion_leaves`), the party lets them go.
//! * **Their pack.** Give and take items (`rpg.give_to`, `rpg.take_from`): they carry for you.
//!
//! Facts for the story: party_size, party_room, in_party_<id>, approval_<id>,
//! approval_tier_<id> (by the member's save id or name slug).

use engine_core::prelude::*;
use engine_core::registry::resolve_entity;
use engine_world::{Died, PersistentId, PersistentIds, StoryEvent};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::api::{arg_str, arg_u32, bump, push_events, who};
use crate::items::{Belongings, Stack};
use crate::reputation::{Opinion, game_hours};
use crate::stats::Attributes;
use crate::{RpgEvent, RpgRecords};

/// A member sees what the player does from this near (m).
pub const SEE_M: f64 = 30.0;
/// A deed liked moves approval this much, a deed disliked this much (before its weight).
pub const LIKE: i32 = 4;
pub const DISLIKE: i32 = -6;
/// Unpaid this many game hours after the wage fell due, a follower goes home.
pub const GRACE_H: f64 = 24.0;
/// The same deed seen twice within this long counts once (a theft is told as a take and a
/// crime) (s).
pub const SAME_DEED_S: f64 = 2.0;

/// The deeds a member can like or dislike: (word, what a toast says, weight).
pub const DEEDS: [(&str, &str, i32); 16] = [
    ("theft", "theft", 1),
    ("lockpicking", "a lock picked", 1),
    ("trespass", "trespass", 1),
    ("violence", "violence on folk", 2),
    ("murder", "murder", 3),
    ("bandits", "bandits fought", 2),
    ("paid", "paid on time", 1),
    ("job", "a job done", 2),
    ("drink", "drink", 1),
    ("deceit", "deceit", 1),
    ("mercy", "mercy shown", 1),
    ("pelting", "a wretch in the stocks pelted", 1),
    ("merry", "a tune for the dance", 1),
    ("charity", "alms given", 1),
    ("help", "a hand lent", 1),
    ("justice", "a thief caught", 1),
];

/// A deed's words for a toast.
pub fn deed_words(deed: &str) -> &str {
    DEEDS.iter().find(|d| d.0 == deed).map_or(deed, |d| d.1)
}

fn deed_weight(deed: &str) -> i32 {
    DEEDS.iter().find(|d| d.0 == deed).map_or(1, |d| d.2)
}

/// Follower (paid) or companion (the story's, free).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Follower,
    Companion,
}

/// On a person who will travel with the player: what they ask and what they think about.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hireable {
    /// Their key in the story's facts (`in_party_<key>`): the game's record id for them.
    pub key: String,
    pub kind: Kind,
    /// Chits a day (followers).
    pub wage: u32,
    /// How they fight: tank, healer, thief, mage, archer.
    pub style: String,
    /// Deeds they approve and disapprove of ([`DEEDS`]).
    pub likes: Vec<String>,
    pub dislikes: Vec<String>,
}

/// One who travels with the player.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Member {
    /// Their save id (`PersistentId`), to find them again after a load; 0 if they have none.
    pub pid: u64,
    /// The facts key (`Hireable::key`), else their name's slug.
    pub key: String,
    pub name: String,
    #[serde(skip)]
    pub who: Option<Entity>,
    pub kind: Kind,
    pub wage: u32,
    pub style: String,
    /// Paid up to this game hour (followers).
    pub paid_until_h: f64,
    /// The wage fell due at this game hour and is still owed.
    pub due_since_h: Option<f64>,
    /// −100..100.
    pub approval: i32,
    pub likes: Vec<String>,
    pub dislikes: Vec<String>,
    /// Deeds the player has seen them react to (the party screen shows these).
    pub known: Vec<String>,
    pub joined_h: f64,
    /// The last deed they reacted to and when (world seconds), so one deed told twice counts
    /// once.
    #[serde(skip)]
    pub last: Option<(String, f64)>,
}

impl Member {
    pub fn tier(&self) -> &'static str {
        tier(self.approval)
    }

    /// What they make of `deed`: their approval change (0: they don't care).
    pub fn judge(&self, deed: &str) -> i32 {
        let w = deed_weight(deed);
        if self.likes.iter().any(|d| d == deed) {
            LIKE * w
        } else if self.dislikes.iter().any(|d| d == deed) {
            DISLIKE * w
        } else {
            0
        }
    }

    /// Their facts key: the game's record id for them ("vessa"), else their name in lower
    /// case with underscores.
    pub fn key(&self) -> String {
        if self.key.is_empty() {
            slug(&self.name)
        } else {
            slug(&self.key)
        }
    }
}

/// The five tiers of approval (wiki play/companions.md).
pub fn tier(approval: i32) -> &'static str {
    match approval {
        a if a < -20 => "Wary",
        a if a < 25 => "Neutral",
        a if a < 50 => "Friendly",
        a if a < 80 => "Loyal",
        _ => "Devoted",
    }
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect()
}

/// Who travels with the player. On the player; saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Party {
    pub members: Vec<Member>,
}

impl Party {
    pub fn index_of(&self, e: Entity) -> Option<usize> {
        self.members.iter().position(|m| m.who == Some(e))
    }
}

/// How many can travel with someone of this Presence: one, two at 7, three at 10.
pub fn room_for(presence: i32) -> usize {
    1 + usize::from(presence >= 7) + usize::from(presence >= 10)
}

/// Finds each member's body again (after a load, or when their body was made anew).
fn resolve(world: &World, party: &mut Party) {
    let ids = world.get_resource::<PersistentIds>();
    for m in &mut party.members {
        let alive = m.who.is_some_and(|e| world.get_entity(e).is_ok());
        if !alive {
            m.who = ids.and_then(|ids| ids.get(PersistentId(m.pid)));
        }
    }
}

/// Takes `who` into the player's party (`days` paid in advance for a follower). Errors say why
/// not, in words.
pub fn recruit(
    world: &mut World,
    player: Entity,
    who: Entity,
    days: u32,
) -> Result<Member, String> {
    if who == player {
        return Err("You can't travel with yourself.".into());
    }
    let hire = world
        .get::<Hireable>(who)
        .cloned()
        .ok_or("They won't travel with you.")?;
    let name = world
        .get::<Name>(who)
        .map_or("someone".to_string(), |n| n.as_str().to_string());
    let presence = world.get::<Attributes>(player).map_or(5, |a| a.presence);
    let mut party = world.get::<Party>(player).cloned().unwrap_or_default();
    resolve(world, &mut party);
    if party.index_of(who).is_some() {
        return Err(format!("{name} is already with you."));
    }
    if party.members.len() >= room_for(presence) {
        return Err(format!(
            "You can lead {} at most (more with Presence).",
            room_for(presence)
        ));
    }
    let now = game_hours(world);
    let days = if hire.kind == Kind::Follower {
        days.max(1)
    } else {
        0
    };
    let cost = u64::from(hire.wage) * u64::from(days);
    if cost > 0 {
        let mut bag = world
            .get_mut::<Belongings>(player)
            .ok_or("You carry nothing.")?;
        if bag.chits < cost {
            return Err(format!(
                "{name} asks {} chits a day, and you have {}.",
                hire.wage, bag.chits
            ));
        }
        bag.chits -= cost;
        bag.dirty = true;
    }
    let m = Member {
        pid: world.get::<PersistentId>(who).map_or(0, |p| p.0),
        key: hire.key.clone(),
        name: name.clone(),
        who: Some(who),
        kind: hire.kind,
        wage: hire.wage,
        style: hire.style.clone(),
        paid_until_h: now + f64::from(days) * 24.0,
        due_since_h: None,
        approval: 0,
        likes: hire.likes.clone(),
        dislikes: hire.dislikes.clone(),
        known: Vec::new(),
        joined_h: now,
        last: None,
    };
    party.members.push(m.clone());
    world.entity_mut(player).insert(party);
    push_events(
        world,
        vec![RpgEvent::Joined {
            who: player,
            member: who,
            name,
            wage: hire.wage,
            days,
        }],
    );
    bump(world);
    Ok(m)
}

/// Lets `who` go (`why`: dismissed, unpaid, left).
pub fn part(world: &mut World, player: Entity, who: Entity, why: &str) -> Result<(), String> {
    let mut party = world.get::<Party>(player).cloned().unwrap_or_default();
    resolve(world, &mut party);
    let i = party.index_of(who).ok_or("They aren't with you.")?;
    let m = party.members.remove(i);
    world.entity_mut(player).insert(party);
    push_events(
        world,
        vec![RpgEvent::Parted {
            who: player,
            member: who,
            name: m.name,
            why: why.to_string(),
        }],
    );
    bump(world);
    Ok(())
}

/// Pays `who` `days` more; paid before it fell due, they approve.
pub fn pay(world: &mut World, player: Entity, who: Entity, days: u32) -> Result<u64, String> {
    let mut party = world.get::<Party>(player).cloned().unwrap_or_default();
    resolve(world, &mut party);
    let i = party.index_of(who).ok_or("They aren't with you.")?;
    let cost = u64::from(party.members[i].wage) * u64::from(days.max(1));
    {
        let mut bag = world
            .get_mut::<Belongings>(player)
            .ok_or("You carry nothing.")?;
        if bag.chits < cost {
            return Err(format!("That's {cost} chits, and you have {}.", bag.chits));
        }
        bag.chits -= cost;
        bag.dirty = true;
    }
    let now = game_hours(world);
    let m = &mut party.members[i];
    let on_time = m.due_since_h.is_none();
    m.paid_until_h = m.paid_until_h.max(now) + f64::from(days.max(1)) * 24.0;
    m.due_since_h = None;
    world.entity_mut(player).insert(party);
    if on_time {
        approve(world, player, who, "paid", None);
    }
    bump(world);
    Ok(cost)
}

/// Moves `who`'s approval for `deed` (by their likes and dislikes, or by `delta` when given)
/// and says so.
pub fn approve(world: &mut World, player: Entity, who: Entity, deed: &str, delta: Option<i32>) {
    let Some(mut party) = world.get::<Party>(player).cloned() else {
        return;
    };
    resolve(world, &mut party);
    let Some(i) = party.index_of(who) else { return };
    let m = &mut party.members[i];
    let d = delta.unwrap_or_else(|| m.judge(deed));
    if d == 0 {
        return;
    }
    m.approval = (m.approval + d).clamp(-100, 100);
    if !m.known.iter().any(|k| k == deed) {
        m.known.push(deed.to_string());
    }
    let ev = RpgEvent::Approval {
        who: player,
        member: who,
        name: m.name.clone(),
        delta: d,
        deed: deed.to_string(),
        tier: m.tier().to_string(),
    };
    world.entity_mut(player).insert(party);
    push_events(world, vec![ev]);
    bump(world);
}

/// What the party saw this frame, for [`judge`]: deeds by the player (from the rules' own
/// events, kills and the village's story words) and NPC AI's partings.
#[derive(Resource, Debug, Default)]
pub struct Seen {
    deeds: Vec<(Entity, String)>,
    left: Vec<Entity>,
}

/// Collects the deeds and partings of this frame (`Update`, in the rules' chain).
pub fn watch(
    mut rpg: MessageReader<RpgEvent>,
    mut died: MessageReader<Died>,
    mut story: MessageReader<StoryEvent>,
    opinions: Query<&Opinion>,
    mut seen: ResMut<Seen>,
) {
    for ev in rpg.read() {
        let deed = match ev {
            RpgEvent::Stole { .. } | RpgEvent::Caught { .. } => "theft",
            RpgEvent::Unlocked {
                how,
                owner: Some(_),
                ..
            } if how == "picked" => "lockpicking",
            RpgEvent::Used { item, .. } if is_drink(item) => "drink",
            _ => continue,
        };
        seen.deeds.push((ev.who(), deed.to_string()));
    }
    for d in died.read() {
        let Some(killer) = d.killer else { continue };
        // Only people count (a wolf is no deed); a bandit is fought, anyone else murdered.
        let Ok(o) = opinions.get(d.entity) else {
            continue;
        };
        let deed = if o.faction == "bandit" {
            "bandits"
        } else {
            "murder"
        };
        seen.deeds.push((killer, deed.into()));
    }
    for s in story.read() {
        let Some(actor) = s.actor else { continue };
        match s.kind.as_str() {
            // Witnessed crimes the rules don't see themselves.
            "witnessed" => {
                let deed = match s.item.as_str() {
                    "trespass" => "trespass",
                    "assault" | "violence" => "violence",
                    _ => continue,
                };
                seen.deeds.push((actor, deed.into()));
            }
            "disguise_blown" | "impersonation" => seen.deeds.push((actor, "deceit".into())),
            // A coin in a beggar's bowl (NPC AI's alms, the game's "Give a chit").
            "alms_given" => seen.deeds.push((actor, "charity".into())),
            // A cutpurse seized in the act (the game's "Seize the cutpurse").
            "thief_caught" => seen.deeds.push((actor, "justice".into())),
            "quest_done" | "job_done" => seen.deeds.push((actor, "job".into())),
            "companion_leaves" => seen.left.push(actor),
            _ => {}
        }
    }
}

fn is_drink(item: &str) -> bool {
    ["ale", "wine", "mead", "spirit", "beer", "cider"]
        .iter()
        .any(|w| item.contains(w))
}

/// Members near enough to see weigh the deeds; wages fall due and go unpaid; members NPC AI
/// says left are let go (`Update`, exclusive).
pub fn judge(world: &mut World) {
    let (deeds, left) = {
        let mut s = world.resource_mut::<Seen>();
        (std::mem::take(&mut s.deeds), std::mem::take(&mut s.left))
    };
    let players: Vec<Entity> = {
        let mut q = world.query_filtered::<Entity, With<Party>>();
        q.iter(world).collect()
    };
    let now_h = game_hours(world);
    let now_s = world.resource::<Time>().elapsed_secs_f64();
    for p in players {
        let Some(mut party) = world.get::<Party>(p).cloned() else {
            continue;
        };
        resolve(world, &mut party);
        let at = world.get::<GlobalTransform>(p).map(|g| g.translation());
        // Partings NPC AI decided.
        for e in &left {
            if party.index_of(*e).is_some() {
                let _ = part(world, p, *e, "left");
            }
        }
        let mut party = world.get::<Party>(p).cloned().unwrap_or_default();
        resolve(world, &mut party);
        // Deeds, weighed by those who saw.
        for (actor, deed) in deeds.iter().filter(|d| d.0 == p) {
            for m in &party.members {
                let Some(e) = m.who else { continue };
                let near = match (at, world.get::<GlobalTransform>(e)) {
                    (Some(a), Some(g)) => g.translation().distance(a) <= SEE_M,
                    _ => true,
                };
                let twice = m
                    .last
                    .as_ref()
                    .is_some_and(|(d, t)| d == deed && now_s - t < SAME_DEED_S);
                if near && !twice && m.judge(deed) != 0 {
                    approve(world, *actor, e, deed, None);
                }
            }
            let mut fresh = world.get::<Party>(p).cloned().unwrap_or_default();
            for m in &mut fresh.members {
                m.last = Some((deed.clone(), now_s));
            }
            world.entity_mut(p).insert(fresh);
        }
        // Wages.
        let mut party = world.get::<Party>(p).cloned().unwrap_or_default();
        resolve(world, &mut party);
        let mut events = Vec::new();
        let mut unpaid = Vec::new();
        for m in &mut party.members {
            if m.kind != Kind::Follower || m.wage == 0 || now_h < m.paid_until_h {
                continue;
            }
            match m.due_since_h {
                None => {
                    m.due_since_h = Some(now_h);
                    if let Some(e) = m.who {
                        events.push(RpgEvent::WageDue {
                            who: p,
                            member: e,
                            name: m.name.clone(),
                            wage: m.wage,
                        });
                    }
                }
                Some(t) if now_h - t >= GRACE_H => unpaid.extend(m.who),
                _ => {}
            }
        }
        if !events.is_empty() {
            world.entity_mut(p).insert(party);
            push_events(world, events);
            bump(world);
        }
        for e in unpaid {
            let _ = part(world, p, e, "unpaid");
        }
    }
}

fn has_seen(s: Res<Seen>) -> bool {
    !s.deeds.is_empty() || !s.left.is_empty()
}

/// Every few seconds even with nothing seen: wages fall due on the clock.
pub fn due_now(time: Res<Time>, mut next: Local<f64>, seen: Res<Seen>) -> bool {
    let now = time.elapsed_secs_f64();
    if has_seen(seen) || now >= *next {
        *next = now + 2.0;
        return true;
    }
    false
}

/// The party as the story and the screens see it.
pub fn party_json(world: &mut World, player: Entity) -> Value {
    let presence = world.get::<Attributes>(player).map_or(5, |a| a.presence);
    let mut party = world.get::<Party>(player).cloned().unwrap_or_default();
    resolve(world, &mut party);
    let now = game_hours(world);
    let members: Vec<Value> = party
        .members
        .iter()
        .map(|m| {
            let carry = m
                .who
                .and_then(|e| world.get::<Belongings>(e))
                .map(|b| {
                    b.stacks
                        .iter()
                        .map(
                            |s| json!({"item": s.item, "count": s.count, "worn": s.worn.is_some()}),
                        )
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            json!({
                "id": m.who.map(|e| e.to_bits()),
                "name": m.name,
                "kind": m.kind,
                "style": m.style,
                "wage": m.wage,
                "days_paid": ((m.paid_until_h - now) / 24.0).max(0.0),
                "due": m.due_since_h.is_some(),
                "approval": m.approval,
                "tier": m.tier(),
                "likes": m.likes.iter().filter(|d| m.known.contains(d)).collect::<Vec<_>>(),
                "dislikes": m.dislikes.iter().filter(|d| m.known.contains(d)).collect::<Vec<_>>(),
                "carry": carry,
            })
        })
        .collect();
    json!({"members": members, "room": room_for(presence)})
}

/// The party's facts for dialogue and quests.
pub fn facts(world: &mut World, player: Entity, f: &mut Map<String, Value>) {
    let presence = world.get::<Attributes>(player).map_or(5, |a| a.presence);
    let party = world.get::<Party>(player).cloned().unwrap_or_default();
    f.insert("party_size".into(), json!(party.members.len()));
    f.insert(
        "party_room".into(),
        json!(room_for(presence).saturating_sub(party.members.len())),
    );
    for m in &party.members {
        let k = m.key();
        f.insert(format!("in_party_{k}"), json!(1));
        f.insert(format!("approval_{k}"), json!(m.approval));
        f.insert(format!("approval_tier_{k}"), json!(m.tier()));
    }
}

/// Moves `count` of `item` from one belongings to another (a member's pack), best quality
/// first, keeping each stack's quality, wear and whose it was (a stolen thing stays stolen).
/// "chit" moves money.
fn hand_over(
    world: &mut World,
    from: Entity,
    to: Entity,
    item: &str,
    count: u32,
) -> Result<u32, String> {
    let records = world.resource::<RpgRecords>().clone();
    if world.get::<Belongings>(to).is_none() {
        world.entity_mut(to).insert(Belongings::default());
    }
    if matches!(item, "chit" | "chits") {
        let n = {
            let mut bag = world
                .get_mut::<Belongings>(from)
                .ok_or("You carry nothing.")?;
            let n = u64::from(count).min(bag.chits);
            bag.chits -= n;
            n
        };
        if n == 0 {
            return Err("No chits to hand over.".into());
        }
        if let Some(mut bag) = world.get_mut::<Belongings>(to) {
            bag.chits += n;
        }
        return Ok(n as u32);
    }
    let moved: Vec<Stack> = {
        let mut bag = world
            .get_mut::<Belongings>(from)
            .ok_or("You carry nothing.")?;
        let mut idx: Vec<usize> = (0..bag.stacks.len())
            .filter(|&i| bag.stacks[i].item == item && bag.stacks[i].worn.is_none())
            .collect();
        idx.sort_by_key(|&i| std::cmp::Reverse(bag.stacks[i].quality));
        let mut left = count;
        let mut out = Vec::new();
        for i in idx {
            if left == 0 {
                break;
            }
            let s = &mut bag.stacks[i];
            let n = left.min(s.count);
            s.count -= n;
            left -= n;
            out.push(Stack {
                count: n,
                ..s.clone()
            });
        }
        bag.stacks.retain(|s| s.count > 0);
        bag.dirty = true;
        out
    };
    let n: u32 = moved.iter().map(|s| s.count).sum();
    if n == 0 {
        let name = records.items.get(item).map_or(item, |d| d.name.as_str());
        return Err(format!("No {name} to hand over."));
    }
    let mut bag = world.get_mut::<Belongings>(to).ok_or("no belongings")?;
    for s in moved {
        if s.condition >= 1.0 {
            bag.add_quality(&records, item, s.count, s.quality, s.stolen_from.as_deref())?;
        } else {
            bag.stacks.push(s);
        }
    }
    bag.dirty = true;
    Ok(n)
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.init_resource::<Seen>()
        .register_component::<Hireable>(
            "Will travel with the player: key (the facts' name for them), kind (follower, \
             companion), wage (chits a day), style \
             (tank, healer, thief, mage, archer), likes and dislikes (deeds: theft, \
             lockpicking, trespass, violence, murder, bandits, paid, job, drink, deceit).",
        )
        .register_component::<Party>(
            "Who travels with the player: members [{pid, name, kind, wage, style, \
             paid_until_h, due_since_h, approval −100..100, likes, dislikes, known, joined_h}].",
        )
        .save_component::<Hireable>()
        .save_component::<Party>();
    app.register_api(
        "rpg.recruit",
        "Takes someone into the player's party: {who, days?} (a follower is paid `days` of \
         their wage in advance, default 1). One at a time, two at Presence 7, three at 10. \
         Returns the member, or why not.",
        r#"{"who": "Vessa Thorn", "days": 2}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let e = resolve_entity(world, args.get("who").ok_or("who?")?)?;
            let m = recruit(world, p, e, arg_u32(&args, "days", 1))?;
            Ok(json!({"ok": true, "name": m.name, "wage": m.wage,
                      "paid_until_h": m.paid_until_h}))
        },
    )
    .register_api(
        "rpg.hire_terms",
        "What someone asks to travel with the player: {who} → {kind (follower, companion), \
         wage (chits a day), style, in_party, room_left, can, why (in words, empty when they \
         can come)}.",
        r#"{"who": "Vessa Thorn"}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let e = resolve_entity(world, args.get("who").ok_or("who?")?)?;
            let Some(h) = world.get::<Hireable>(e).cloned() else {
                return Ok(json!({"can": false, "why": "They won't travel with you."}));
            };
            let presence = world.get::<Attributes>(p).map_or(5, |a| a.presence);
            let mut party = world.get::<Party>(p).cloned().unwrap_or_default();
            resolve(world, &mut party);
            let in_party = party.index_of(e).is_some();
            let room_left = room_for(presence).saturating_sub(party.members.len());
            let chits = world.get::<Belongings>(p).map_or(0, |b| b.chits);
            let why = if in_party {
                "They're already with you.".to_string()
            } else if room_left == 0 {
                format!("You can lead {} at most.", room_for(presence))
            } else if h.kind == Kind::Follower && chits < u64::from(h.wage) {
                format!("They ask {} chits a day, and you have {chits}.", h.wage)
            } else {
                String::new()
            };
            Ok(
                json!({"kind": h.kind, "wage": h.wage, "style": h.style, "in_party": in_party,
                      "room_left": room_left, "can": why.is_empty(), "why": why}),
            )
        },
    )
    .register_api(
        "rpg.dismiss",
        "Parts with a member of the party: {who}.",
        r#"{"who": "Vessa Thorn"}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let e = resolve_entity(world, args.get("who").ok_or("who?")?)?;
            part(world, p, e, "dismissed")?;
            Ok(json!({"ok": true}))
        },
    )
    .register_api(
        "rpg.pay_wage",
        "Pays a follower `days` more of their wage: {who, days?}. Paid before it falls due, \
         they approve.",
        r#"{"who": "Vessa Thorn", "days": 3}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let e = resolve_entity(world, args.get("who").ok_or("who?")?)?;
            let cost = pay(world, p, e, arg_u32(&args, "days", 1))?;
            Ok(json!({"ok": true, "chits": cost}))
        },
    )
    .register_api(
        "rpg.party",
        "The party: {members [{id, name, kind, style, wage, days_paid, due, approval, tier, \
         likes and dislikes seen, carry}], room}.",
        "{}",
        |world, args| {
            let p = who(world, &args)?;
            Ok(party_json(world, p))
        },
    )
    .register_api(
        "rpg.approve",
        "Changes a member's approval: {who, delta, deed?} (a story's choice); or with only a \
         deed, by their likes and dislikes.",
        r#"{"who": "Vessa Thorn", "delta": 5, "deed": "job"}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let e = resolve_entity(world, args.get("who").ok_or("who?")?)?;
            let deed = args.get("deed").and_then(Value::as_str).unwrap_or("story");
            let delta = args.get("delta").and_then(Value::as_i64).map(|d| d as i32);
            approve(world, p, e, deed, delta);
            Ok(json!({"ok": true}))
        },
    )
    .register_api(
        "rpg.give_to",
        "Hands a member items from the player's pack: {who, item, count?}.",
        r#"{"who": "Vessa Thorn", "item": "bandage", "count": 2}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let e = resolve_entity(world, args.get("who").ok_or("who?")?)?;
            let item = arg_str(&args, "item")?.to_string();
            let n = hand_over(world, p, e, &item, arg_u32(&args, "count", 1))?;
            bump(world);
            Ok(json!({"ok": true, "count": n}))
        },
    )
    .register_api(
        "rpg.take_from",
        "Takes items from a member's pack: {who, item, count?}.",
        r#"{"who": "Vessa Thorn", "item": "bandage"}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let e = resolve_entity(world, args.get("who").ok_or("who?")?)?;
            if world
                .get::<Party>(p)
                .is_none_or(|party| !party.members.iter().any(|m| m.who == Some(e)))
            {
                return Err("They aren't with you.".into());
            }
            let item = arg_str(&args, "item")?.to_string();
            let n = hand_over(world, e, p, &item, arg_u32(&args, "count", 1))?;
            bump(world);
            Ok(json!({"ok": true, "count": n}))
        },
    )
    .register_api(
        "rpg.hand_back",
        "Hands back to the player what someone holds for them (arms left with a host, taken \
         by the watch), whole: each stack's quality, wear, enchantment and owner kept, no party \
         needed: {from, item, count? (1; \"all\" for every one), wear? (put it on again)} -> \
         {ok, count, worn}.",
        r#"{"from": "Aldous Penn", "item": "arming_sword", "wear": true}"#,
        |world, args| {
            let p = who(world, &json!({}))?;
            let e = resolve_entity(world, args.get("from").ok_or("from?")?)?;
            let item = arg_str(&args, "item")?.to_string();
            let count = if args.get("count").and_then(Value::as_str) == Some("all") {
                u32::MAX
            } else {
                arg_u32(&args, "count", 1)
            };
            let n = hand_over(world, e, p, &item, count)?;
            let mut worn = false;
            if args.get("wear").and_then(Value::as_bool) == Some(true) {
                let records = world.resource::<RpgRecords>().clone();
                if let Some(mut bag) = world.get_mut::<Belongings>(p) {
                    worn = bag.equip(&records, &item).is_ok();
                }
            }
            bump(world);
            Ok(json!({"ok": true, "count": n, "worn": worn}))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the watch took, or a host kept, comes back whole: its quality and enchantment kept,
    /// and on again when asked.
    #[test]
    fn arms_left_with_someone_come_back_whole() {
        use engine_core::registry::call_api;
        let mut app = App::new();
        app.world.resource_mut::<EngineConfig>().headless = true;
        app.add_plugins((
            engine_world::WorldPlugin,
            crate::RpgPlugin {
                records: Some(RpgRecords::base()),
            },
        ));
        let me = app
            .world
            .spawn((Name::new("Wren"), engine_world::Interactor))
            .id();
        call_api(
            &mut app.world,
            "rpg.new_character",
            json!({"name": "Wren", "origin": "valley_hand", "points": ["strength", "agility"],
                   "keepsake": "nothing"}),
        )
        .unwrap();
        let reeve = app
            .world
            .spawn((Name::new("Aldous Penn"), Belongings::default()))
            .id();
        call_api(
            &mut app.world,
            "rpg.give",
            json!({"item": "sabre", "quality": "Masterwork"}),
        )
        .unwrap();
        call_api(
            &mut app.world,
            "rpg.give_to",
            json!({"who": reeve.to_bits(), "item": "sabre"}),
        )
        .unwrap();
        let has = |app: &App, e: Entity| {
            app.world.get::<Belongings>(e).is_some_and(|b| {
                b.stacks
                    .iter()
                    .any(|s| s.item == "sabre" && s.quality == crate::Quality::Masterwork)
            })
        };
        assert!(has(&app, reeve) && !has(&app, me));
        let r = call_api(
            &mut app.world,
            "rpg.hand_back",
            json!({"from": "Aldous Penn", "item": "sabre", "wear": true}),
        )
        .unwrap();
        assert_eq!(r["count"], 1, "{r}");
        assert_eq!(r["worn"], true, "{r}");
        assert!(has(&app, me) && !has(&app, reeve));
        let records = app.world.resource::<RpgRecords>().clone();
        let held = app
            .world
            .get::<Belongings>(me)
            .and_then(|b| b.main_hand(&records).map(|d| d.id.clone()));
        assert_eq!(held.as_deref(), Some("sabre"));
    }

    #[test]
    fn presence_makes_room_and_approval_falls_in_five_tiers() {
        assert_eq!(room_for(5), 1);
        assert_eq!(room_for(7), 2);
        assert_eq!(room_for(10), 3);
        assert_eq!(tier(-30), "Wary");
        assert_eq!(tier(0), "Neutral");
        assert_eq!(tier(30), "Friendly");
        assert_eq!(tier(60), "Loyal");
        assert_eq!(tier(90), "Devoted");
        let m = Member {
            likes: vec!["bandits".into()],
            dislikes: vec!["theft".into(), "murder".into()],
            ..Default::default()
        };
        assert_eq!(m.judge("bandits"), LIKE * 2);
        assert_eq!(m.judge("theft"), DISLIKE);
        assert_eq!(m.judge("murder"), DISLIKE * 3);
        assert_eq!(m.judge("drink"), 0);
        assert_eq!(deed_words("bandits"), "bandits fought");
    }
}
