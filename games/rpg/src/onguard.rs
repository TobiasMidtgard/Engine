//! Thieves about: the West End on its guard (the wiki's Reputation, "The world adapts": "break
//! down doors and the doors get thicker"; Stealth's "A house that was burgled locks its windows
//! next time", which watch.rs keeps for the one house).
//!
//! One theft is a household's bad luck. Two within a week ([`AT_ONCE`], [`WEEK_H`]) are thieves
//! about, and the whole West End takes it so, whoever the thief is (the hero, or Col Fenner the
//! cutpurse at the market):
//!
//! * **Locked up.** Every home locks its outer doors at night, latches its casements and keeps
//!   its lamps burning till dawn, as a burgled home does ([`crate::watch::guard_until`] for each
//!   while it lasts): a lane that went dark at bedtime shows a light in every window, and every
//!   door wants picking.
//! * **On the board.** The reeve, Aldous Penn, pins "Thieves about" on Halfbell's board
//!   ([`NOTICE`]), naming what went this week ([`taken`]).
//! * **Cried.** The crier has it at his next bell, once ([`CRY`]).
//! * **The watch.** The watch keep their eyes open ([`crate::watch::watchful`], "robbed"):
//!   harder to come up behind, quicker to find a body, looking round as they stand.
//!
//! It lasts [`GUARD_H`] past the last theft; then the notice comes down and the homes let their
//! guard down with it (a home robbed itself keeps its own longer).
//!
//! The thefts it hears of ([`KINDS`]): a home's things found gone (`theft_found`), work or the
//! baker's board robbed while the keeper was in (`work_robbed`, `board_robbed`), washing gone
//! off the line (`washing_missed`), a purse cut (`cut_purse`), a horse taken (`horse_stolen`),
//! and a theft seen (`crime`, but for a kidnapping). The same theft heard twice within
//! [`SAME_H`] is one.
//!
//! Story event `thieves_about` (place `westend`, amount the thefts this week) as it begins.

use engine::prelude::*;
use engine::world::StoryEvent;
use engine_rpg::reputation::game_hours;
use serde::{Deserialize, Serialize};

use crate::notices::{Notice, Notices};

/// The story words of a theft, as the Valley's modules tell them.
pub const KINDS: [&str; 7] = [
    "theft_found",
    "work_robbed",
    "board_robbed",
    "washing_missed",
    "cut_purse",
    "horse_stolen",
    "crime",
];
/// Thefts within a week that make thieves about.
pub const AT_ONCE: usize = 2;
/// A week, game hours.
pub const WEEK_H: f64 = 7.0 * 24.0;
/// How long the West End stays on its guard after the last theft, game hours.
pub const GUARD_H: f64 = 5.0 * 24.0;
/// The same theft heard again within this is one, game hours.
pub const SAME_H: f64 = 1.0;
/// The reeve's notice.
pub const NOTICE: &str = "thieves_about";
/// Its board.
pub const BOARD: &str = "halfbell";
/// What the crier cries ("Hear the news: ...!").
pub const CRY: &str =
    "bar your doors at night, good people: there are thieves about in the West End";
/// The theft words that aren't theft.
const NOT_THEFT: [&str; 1] = ["kidnapping"];
/// Real seconds between looks.
const EVERY_S: f32 = 2.0;

/// The thefts heard of and how the West End stands (saved).
#[derive(Resource, Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OnGuard {
    /// The thefts heard of: (story word, what or where, game hour).
    pub thefts: Vec<(String, String, f64)>,
    /// Since when (game hours) the West End has been on its guard; `None`: it isn't.
    pub since: Option<f64>,
    /// The crier has it this time.
    pub cried: bool,
}

impl OnGuard {
    /// The last theft heard of by `now_h`.
    pub fn last(&self, now_h: f64) -> Option<f64> {
        self.thefts
            .iter()
            .map(|t| t.2)
            .filter(|h| *h <= now_h)
            .reduce(f64::max)
    }

    /// The thefts of the week before `now_h`.
    pub fn this_week(&self, now_h: f64) -> Vec<&(String, String, f64)> {
        self.thefts
            .iter()
            .filter(|t| t.2 <= now_h && now_h - t.2 <= WEEK_H)
            .collect()
    }
}

/// Hears of a theft. False if it isn't one, or was heard already.
pub fn hear(g: &mut OnGuard, kind: &str, what: &str, at_h: f64) -> bool {
    if !KINDS.contains(&kind) || (kind == "crime" && NOT_THEFT.contains(&what)) {
        return false;
    }
    if g.thefts
        .iter()
        .any(|(k, w, h)| k == kind && w == what && (at_h - h).abs() < SAME_H)
    {
        return false;
    }
    g.thefts.push((kind.to_string(), what.to_string(), at_h));
    g.thefts.retain(|t| at_h - t.2 <= 2.0 * WEEK_H);
    true
}

/// Whether there are thieves about at `now_h`: from the second theft within a week, until
/// [`GUARD_H`] past the last.
pub fn about(g: &OnGuard, now_h: f64) -> bool {
    let Some(last) = g.last(now_h) else {
        return false;
    };
    now_h - last <= GUARD_H && (g.since.is_some() || g.this_week(now_h).len() >= AT_ONCE)
}

/// Until when the homes keep their guard up (game hours).
pub fn until(g: &OnGuard, now_h: f64) -> f64 {
    g.last(now_h).unwrap_or(now_h) + GUARD_H
}

/// A theft as the reeve puts it, one and many.
fn said_as(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "theft_found" => ("a home robbed", "homes robbed"),
        "work_robbed" => (
            "work taken from before a maker's door",
            "makers' work taken from before their doors",
        ),
        "board_robbed" => (
            "loaves taken off the baker's board",
            "loaves taken off the baker's board, time and again",
        ),
        "washing_missed" => ("washing gone off a line", "washing gone off the lines"),
        "cut_purse" => ("a purse cut", "purses cut"),
        "horse_stolen" => ("a horse taken", "horses taken"),
        _ => ("a theft seen done", "thefts seen done"),
    }
}

fn count(n: usize) -> String {
    match n {
        2 => "two".into(),
        3 => "three".into(),
        4 => "four".into(),
        5 => "five".into(),
        n => n.to_string(),
    }
}

/// What went this week, in the reeve's words, the kinds in the order first heard ("two homes
/// robbed and a purse cut").
pub fn taken(g: &OnGuard, now_h: f64) -> String {
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for (k, _, _) in g.this_week(now_h) {
        match kinds.iter_mut().find(|e| e.0 == k.as_str()) {
            Some(e) => e.1 += 1,
            None => kinds.push((k.as_str(), 1)),
        }
    }
    let parts: Vec<String> = kinds
        .into_iter()
        .map(|(k, n)| {
            let (one, many) = said_as(k);
            if n == 1 {
                one.to_string()
            } else {
                format!("{} {many}", count(n))
            }
        })
        .collect();
    match parts.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// The reeve's notice as it stands at `now_h`.
pub fn notice(g: &OnGuard, now_h: f64) -> Notice {
    Notice {
        id: NOTICE.into(),
        board: BOARD.into(),
        sort: "notice".into(),
        title: "Thieves about".into(),
        text: format!(
            "STAND-IN. {} in the West End this week. Bar your doors and latch your shutters at \
             night, and keep your purses close at the market. Any who saw anything, come to me \
             at the Penns'.",
            capital(&taken(g, now_h))
        ),
        from: "Aldous Penn, Reeve of the Valley".into(),
        ..Default::default()
    }
}

/// Hears of a theft now (the tour's and the story's way in) and looks at once.
pub fn heard_of(world: &mut World, kind: &str, what: &str) -> bool {
    let now_h = game_hours(world);
    let new = hear(&mut world.resource_mut::<OnGuard>(), kind, what, now_h);
    if new {
        look(world);
    }
    new
}

/// Every theft story word heard (`Update`).
fn heard(mut commands: Commands, mut events: MessageReader<StoryEvent>) {
    for ev in events.read() {
        if !KINDS.contains(&ev.kind.as_str()) {
            continue;
        }
        let what = if ev.item.is_empty() {
            ev.place.clone()
        } else {
            ev.item.clone()
        };
        let kind = ev.kind.clone();
        commands.queue(move |world: &mut World| {
            heard_of(world, &kind, &what);
        });
    }
}

/// The notice up as it stands (written again if what went has grown), the open board with it.
fn pin(world: &mut World, n: Notice) {
    {
        let mut s = world.get_resource_or_insert_with(Notices::default);
        if s.pinned.contains(&n) {
            return;
        }
        s.pinned.retain(|p| p.id != n.id);
        s.taken.remove(&n.id);
        s.pinned.push(n);
    }
    crate::notices::refresh(world);
}

fn unpin(world: &mut World) {
    if let Some(mut s) = world.get_resource_mut::<Notices>()
        && s.pinned.iter().any(|p| p.id == NOTICE)
    {
        s.pinned.retain(|p| p.id != NOTICE);
    }
    crate::notices::refresh(world);
}

/// How the West End stands now, and what it does about it.
fn look(world: &mut World) {
    let now_h = game_hours(world);
    let g = world.resource::<OnGuard>().clone();
    if !about(&g, now_h) {
        if g.since.is_some() {
            {
                let mut g = world.resource_mut::<OnGuard>();
                g.since = None;
                g.cried = false;
            }
            unpin(world);
            tracing::info!("onguard: the West End lets its guard down");
        }
        return;
    }
    if g.since.is_none() {
        world.resource_mut::<OnGuard>().since = Some(now_h);
        let n = g.this_week(now_h).len();
        world.write_message(StoryEvent {
            kind: "thieves_about".into(),
            place: crate::village::WESTEND_NAME.into(),
            amount: n as f64,
            ..Default::default()
        });
        tracing::info!("onguard: thieves about ({n} this week): the West End on its guard");
    }
    pin(world, notice(&g, now_h));
    if !g.cried && crate::cries::send(world, CRY.to_string(), None) {
        world.resource_mut::<OnGuard>().cried = true;
    }
    let until = until(&g, now_h);
    for h in &crate::village::HOUSES {
        crate::watch::guard_until(world, &h.room(), until);
    }
    let watch: Vec<Entity> = world
        .get_resource::<crate::watch::Shifts>()
        .map(|s| {
            s.all
                .iter()
                .flat_map(|x| [x.outgoing, x.incoming])
                .collect()
        })
        .unwrap_or_default();
    for e in watch {
        if !crate::watch::is_watchful(world, e) {
            crate::watch::watchful(world, e, "robbed");
        }
    }
}

/// Now and then, how the West End stands (`Update`).
fn keep(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 {
        return;
    }
    *next = EVERY_S;
    look(world);
}

/// For the tour's log.
pub fn summary(world: &World) -> String {
    let Some(g) = world.get_resource::<OnGuard>() else {
        return "no OnGuard".into();
    };
    let now_h = game_hours(world);
    let pinned = world
        .get_resource::<Notices>()
        .is_some_and(|s| s.pinned.iter().any(|p| p.id == NOTICE));
    let locked: Vec<String> = world
        .get_resource::<crate::watch::Burgled>()
        .map(|b| b.rooms.iter().map(|(r, _)| r.clone()).collect())
        .unwrap_or_default();
    format!(
        "thefts {:?}; about {}; since {:?}; cried {}; notice up {pinned}; guarded homes {locked:?}; \
         taken \"{}\"",
        g.thefts,
        about(g, now_h),
        g.since,
        g.cried,
        taken(g, now_h)
    )
}

pub fn register(app: &mut App) {
    use engine::world::SaveAppExt;
    app.init_resource::<OnGuard>()
        .save_resource::<OnGuard>()
        .add_systems(Update, (heard, keep).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One theft is bad luck; a second within the week sets the West End on its guard, which
    /// holds for five days past the last and then lets go.
    #[test]
    fn two_thefts_in_a_week_set_the_west_end_on_its_guard() {
        let mut g = OnGuard::default();
        assert!(hear(&mut g, "theft_found", "westend.holm", 100.0));
        assert!(!about(&g, 101.0));
        // The same heard again is one; a kidnapping is no theft.
        assert!(!hear(&mut g, "theft_found", "westend.holm", 100.5));
        assert!(!hear(&mut g, "crime", "kidnapping", 102.0));
        assert!(!hear(&mut g, "wedded", "x", 102.0));
        assert!(!about(&g, 103.0));
        // Eight days on, the first is past the week: still one.
        assert!(hear(&mut g, "cut_purse", "purse", 100.0 + 8.0 * 24.0));
        assert!(!about(&g, 100.0 + 8.0 * 24.0));
        assert!(hear(&mut g, "board_robbed", "loaf", 300.0));
        assert!(about(&g, 300.0));
        g.since = Some(300.0);
        assert!(about(&g, 300.0 + GUARD_H - 1.0));
        assert!(!about(&g, 300.0 + GUARD_H + 1.0));
        assert_eq!(until(&g, 301.0), 300.0 + GUARD_H);
    }

    #[test]
    fn the_reeve_names_what_went() {
        let mut g = OnGuard::default();
        hear(&mut g, "theft_found", "westend.holm", 10.0);
        hear(&mut g, "cut_purse", "purse", 11.0);
        hear(&mut g, "theft_found", "westend.lowe", 12.0);
        assert_eq!(taken(&g, 13.0), "two homes robbed and a purse cut");
        hear(&mut g, "washing_missed", "westend.vell", 13.0);
        assert_eq!(
            taken(&g, 14.0),
            "two homes robbed, a purse cut and washing gone off a line"
        );
        let n = notice(&g, 14.0);
        assert!(
            n.text
                .starts_with("STAND-IN. Two homes robbed, a purse cut")
        );
        assert_eq!((n.board.as_str(), n.sort.as_str()), (BOARD, "notice"));
        assert!(!n.can_take());
    }
}
