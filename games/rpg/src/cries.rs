//! The crier cries the Valley's own news: what is up on Halfbell's board, and the stranger's
//! good turns; one who stands and hears a bounty cried knows where to go.
//!
//! Fenwick Marsh rings his handbell at the West End's cross at nine, noon and five and reads
//! the news to whoever gathers ([`engine_npc::crier`]), but all the Valley gave him was its
//! burials, weddings and thefts: the bounties and jobs on the board at Halfbell, a day's walk
//! off for some, were never cried. Now:
//!
//! * **The board, cried.** Each morning the next [`A_DAY`] of the bounties, jobs and news on
//!   Halfbell's board ([`crate::notices`]), in turn, go to the crier as news of the day, in
//!   the Valley's words ([`notice_words`]): "Hear the news: wanted, the Burnt Mill gang, forty
//!   chits on their heads, the notice up on Halfbell's board!"
//! * **Thanks.** A day the stranger lent a hand about the place (a deed of help, healing,
//!   rescue or defence in the Valley's reckoning), the crier gives them thanks for it.
//! * **Heard.** The hero within [`HEAR_M`] of the crier as a bounty on one of the Valley's
//!   places is read has heard of it: on the map with "Heard of ..." (round 71's
//!   [`crate::rumours::hear`]).
//!
//! As the crier's bill of the old towns: lost goods, rewards and wanted men, paid for by whoever
//! wanted them cried.

use engine::prelude::*;
use engine::world::{GameClock, StoryEvent};
use engine_npc::crier::{Criers, News};
use engine_rpg::Reputation;

use crate::flow::hero;
use crate::notices::Notice;

/// The board whose notices are cried.
pub const BOARD: &str = "halfbell";
/// Notices sent to the crier each day.
pub const A_DAY: usize = 2;
/// A cry is heard within this of the crier (m).
pub const HEAR_M: f64 = 22.0;
/// A good turn this recent is thanked for (game hours).
pub const DEEDS_H: f64 = 24.0;
/// The news is sent from this hour of the day.
pub const FROM_H: f64 = 6.0;
/// The deed kinds thanked for.
const GOOD: [&str; 4] = ["help", "heal", "rescue", "defend"];
const THANKS: &str =
    "the West End gives its thanks to the stranger who has been lending a hand about the place";

/// What has been sent to the crier and heard of it.
#[derive(Resource, Debug, Clone, Default)]
pub struct Cries {
    /// The day the board's news was last sent.
    pub sent_on: Option<u64>,
    /// The day thanks were last sent.
    pub thanked_on: Option<u64>,
    /// Sent: the words and the place of the Valley's it tells of.
    pub sent: Vec<(String, Option<&'static str>)>,
    /// Cried in the hero's hearing, in order.
    pub heard: Vec<String>,
    /// Every proclaim cried, in order (for the tour's log).
    pub cried: Vec<String>,
}

/// The place of the Valley's a notice tells of (round 71's places).
pub fn place_of(n: &Notice) -> Option<&'static str> {
    let id = match (n.dungeon.as_deref(), n.id.as_str()) {
        (Some(d), _) => d,
        (None, "mill_gang") => "burnt_mill",
        _ => return None,
    };
    crate::rumours::rumour(id).map(|r| r.id)
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_lowercase().chain(c).collect())
        .unwrap_or_default()
}

/// A number of chits as the crier says it.
pub fn chits_words(n: u32) -> String {
    const SMALL: [&str; 13] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
        "eleven", "twelve",
    ];
    const TENS: [&str; 10] = [
        "", "ten", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let words = match n {
        0..=12 => SMALL[n as usize].to_string(),
        13..=19 => format!(
            "{}teen",
            ["thir", "four", "fif", "six", "seven", "eigh", "nine"][n as usize - 13]
        ),
        20..=99 if n.is_multiple_of(10) => TENS[n as usize / 10].to_string(),
        20..=99 => format!("{}-{}", TENS[n as usize / 10], SMALL[n as usize % 10]),
        _ => n.to_string(),
    };
    format!("{words} chit{}", if n == 1 { "" } else { "s" })
}

/// A notice in the crier's words, after his "Hear the news:" (no closing mark: he adds it, and
/// no underscores: he reads them as spaces).
pub fn notice_words(n: &Notice, reward: u32) -> String {
    let board = "the notice up on Halfbell's board";
    let title = lower_first(n.title.trim_end_matches(['.', '!']));
    let text = match (n.sort.as_str(), n.title.strip_prefix("Wanted: ")) {
        ("bounty", Some(who)) if reward > 0 => {
            format!(
                "wanted, {who}, {} on their heads, {board}",
                chits_words(reward)
            )
        }
        ("bounty", Some(who)) => format!("wanted, {who}, {board}"),
        ("bounty", None) if reward > 0 => format!(
            "{title}, {} to whoever puts an end to it, {board}",
            chits_words(reward)
        ),
        ("job", _) if reward > 0 => format!("{title}, {} for it, {board}", chits_words(reward)),
        _ => format!("{title}, {board}"),
    };
    text.replace('_', " ")
        .trim_end_matches(['.', '!'])
        .to_string()
}

/// The board's notices the crier may cry: bounties, jobs and news still hanging.
pub fn criable(world: &World) -> Vec<Notice> {
    crate::notices::on_board(world, BOARD)
        .into_iter()
        .filter(|n| matches!(n.sort.as_str(), "bounty" | "job" | "news"))
        .collect()
}

fn now_h(world: &World) -> f64 {
    world
        .get_resource::<GameClock>()
        .map_or(0.0, |c| c.total_hours())
}

/// Sends `words` to the crier as news of now (once: the same words already waiting are left).
pub fn send(world: &mut World, words: String, place: Option<&'static str>) -> bool {
    let at_h = now_h(world);
    let Some(mut c) = world.get_resource_mut::<Criers>() else {
        return false;
    };
    if c.news.iter().any(|n| n.word == words) {
        return false;
    }
    c.news.push(News {
        word: words.clone(),
        about: String::new(),
        of: None,
        at_h,
        told: 0,
    });
    world.resource_mut::<Cries>().sent.push((words, place));
    true
}

/// Sends notice `id` (on Halfbell's board) to the crier now. False if it isn't hanging, or is
/// waiting already.
pub fn cry_notice(world: &mut World, id: &str) -> bool {
    let Some(n) = criable(world).into_iter().find(|n| n.id == id) else {
        return false;
    };
    let r = crate::notices::reward(world, &n);
    send(world, notice_words(&n, r), place_of(&n))
}

/// Each morning the board's next notices, and thanks for a recent good turn (`Update`, every
/// couple of seconds).
fn feed(world: &mut World, mut next: Local<f32>) {
    *next -= world.resource::<Time>().delta_secs();
    if *next > 0.0 || !world.contains_resource::<Criers>() {
        return;
    }
    *next = 2.0;
    let Some((day, hour)) = world
        .get_resource::<GameClock>()
        .map(|c| (c.day(), c.hour()))
    else {
        return;
    };
    if hour < FROM_H {
        return;
    }
    if world.resource::<Cries>().sent_on != Some(day) {
        world.resource_mut::<Cries>().sent_on = Some(day);
        let all = criable(world);
        if !all.is_empty() {
            let start = (day as usize * A_DAY) % all.len();
            for k in 0..A_DAY.min(all.len()) {
                let n = &all[(start + k) % all.len()];
                let r = crate::notices::reward(world, n);
                send(world, notice_words(n, r), place_of(n));
            }
        }
    }
    if world.resource::<Cries>().thanked_on != Some(day) {
        let now = now_h(world);
        let helped = hero(world)
            .and_then(|h| world.get::<Reputation>(h))
            .is_some_and(|r| {
                r.deeds
                    .iter()
                    .any(|d| GOOD.contains(&d.kind.as_str()) && now - d.at_h <= DEEDS_H)
            });
        if helped {
            world.resource_mut::<Cries>().thanked_on = Some(day);
            send(world, THANKS.to_string(), None);
        }
    }
}

/// The crier's proclaims: heard by the hero near enough, a bounty on one of the Valley's places
/// put on the map (`Update`).
fn listen(mut commands: Commands, mut events: MessageReader<StoryEvent>) {
    for ev in events.read() {
        if ev.kind != "proclaim" {
            continue;
        }
        let (crier, item) = (ev.actor, ev.item.clone());
        commands.queue(move |world: &mut World| {
            world.resource_mut::<Cries>().cried.push(item.clone());
            let (Some(c), Some(h)) = (crier, hero(world)) else {
                return;
            };
            let near = match (
                world.get::<Transform>(c).map(|t| t.translation),
                world.get::<Transform>(h).map(|t| t.translation),
            ) {
                (Some(a), Some(b)) => (a - b).with_y(0.0).length() <= HEAR_M,
                _ => false,
            };
            if !near {
                return;
            }
            let place = world
                .resource::<Cries>()
                .sent
                .iter()
                .find(|(w, _)| *w == item)
                .and_then(|(_, p)| *p);
            world.resource_mut::<Cries>().heard.push(item);
            if let Some(p) = place {
                crate::rumours::hear(world, p, c);
            }
        });
    }
}

/// The crier's news and what the hero heard, for the tour's log.
pub fn summary(world: &mut World) -> String {
    let crying = world
        .get_resource::<Criers>()
        .and_then(|c| c.crying().cloned())
        .map(|c| (format!("{:?}", c.stage), c.crowd.len(), c.items.len()));
    let waiting: Vec<String> = world
        .get_resource::<Criers>()
        .map(|c| {
            c.news
                .iter()
                .map(|n| format!("{} ({})", n.item(), n.told))
                .collect()
        })
        .unwrap_or_default();
    let s = world.resource::<Cries>().clone();
    format!(
        "crying {crying:?}; news {waiting:?}; sent {} (on {:?}), cried {:?}, heard {:?}",
        s.sent.len(),
        s.sent_on,
        s.cried,
        s.heard
    )
}

pub fn register(app: &mut App) {
    app.init_resource::<Cries>()
        .add_systems(Update, (feed, listen).chain());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: &str, sort: &str, title: &str, reward: u32, dungeon: Option<&str>) -> Notice {
        Notice {
            id: id.into(),
            sort: sort.into(),
            title: title.into(),
            reward,
            dungeon: dungeon.map(str::to_string),
            ..Default::default()
        }
    }

    #[test]
    fn chits_are_said_in_words() {
        assert_eq!(chits_words(1), "one chit");
        assert_eq!(chits_words(5), "five chits");
        assert_eq!(chits_words(15), "fifteen chits");
        assert_eq!(chits_words(40), "forty chits");
        assert_eq!(chits_words(64), "sixty-four chits");
        assert_eq!(chits_words(250), "250 chits");
    }

    /// The board's notices in the crier's words, each to its place; nothing the crier would
    /// read wrong (an underscore, a closing mark of its own).
    #[test]
    fn the_board_is_cried_in_the_valleys_words() {
        let gang = notice(
            "mill_gang",
            "bounty",
            "Wanted: the Burnt Mill gang",
            40,
            None,
        );
        assert_eq!(
            notice_words(&gang, 40),
            "wanted, the Burnt Mill gang, forty chits on their heads, the notice up on Halfbell's board"
        );
        assert_eq!(place_of(&gang), Some("burnt_mill"));
        let dead = notice(
            "barrow_bounty",
            "bounty",
            "The dead walk at Ruthven",
            0,
            Some("barrows_of_ruthven"),
        );
        assert_eq!(
            notice_words(&dead, 30),
            "the dead walk at Ruthven, thirty chits to whoever puts an end to it, the notice up on Halfbell's board"
        );
        assert_eq!(place_of(&dead), Some(crate::barrow::ID));
        let ford = notice("ford_high", "news", "The ford is high.", 0, None);
        assert_eq!(
            notice_words(&ford, 0),
            "the ford is high, the notice up on Halfbell's board"
        );
        assert_eq!(place_of(&ford), None);
        for n in [&gang, &dead] {
            let w = notice_words(n, 12);
            assert!(
                !w.contains('_') && !w.ends_with('!') && !w.ends_with('.'),
                "{w}"
            );
        }
    }
}
