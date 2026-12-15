//! Bones: the tavern dice game (six dice, push your luck), its scoring, a game between two, and
//! how the people who play it play. The game throws the dice on the table and draws the board;
//! these are the rules and the numbers.
//!
//! * **A turn**: throw the dice, set aside dice that score (every die set aside must count),
//!   then throw the rest again or bank what the turn has made. A throw where nothing scores is
//!   a bust: the turn's points are lost. Set all six aside and all six are thrown again (hot
//!   dice). The first to the game's target wins the stake from the other.
//! * **Scoring** ([`score`]): a one 100, a five 50; three of a kind its face times 100 (three
//!   ones 1000), and each die past three doubles it; one to five 500, two to six 750, one to
//!   six 1500.
//! * **The players** ([`DicePlayer`], records kind `dice_player`): who plays, where, for how
//!   much and to what target, how much nerve they have (a cautious player banks early, a
//!   bold one throws on), and what they say (STAND-IN lines until the story's).
//!
//! The `rpg.dice` call lists who plays where. Story events (written by the game): `dice_won`,
//! `dice_lost` (target: the other player's record, amount: the stake).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::RpgRecords;
use crate::fishing::Dice as Rng;

/// Someone who plays Bones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DicePlayer {
    pub id: String,
    /// Their person record (people), whose body sits at the table.
    pub person: String,
    pub name: String,
    /// Where they play: a room or place id ("tavern.common", "halfbell.common").
    pub place: String,
    /// 0 banks at the first chance, 1 throws on into the teeth of it.
    pub nerve: f32,
    /// What they will play for, chits (least, most).
    pub stakes: [u32; 2],
    /// First to this many points wins.
    pub target: u32,
    /// What they say: greet, win, lose, bust, bold (throwing on), bank. STAND-IN.
    pub lines: std::collections::BTreeMap<String, String>,
}

impl Default for DicePlayer {
    fn default() -> Self {
        Self {
            id: String::new(),
            person: String::new(),
            name: String::new(),
            place: String::new(),
            nerve: 0.5,
            stakes: [10, 50],
            target: 2000,
            lines: Default::default(),
        }
    }
}

impl DicePlayer {
    /// A line of theirs, or `fallback`.
    pub fn line<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.lines.get(key).map_or(fallback, String::as_str)
    }
}

/// The dice in a game.
pub const DICE: usize = 6;

/// What a set of dice scores when every one of them counts; `None` if any doesn't (or the set
/// is empty).
pub fn score(dice: &[u8]) -> Option<u32> {
    if dice.is_empty() || dice.iter().any(|&d| !(1..=6).contains(&d)) {
        return None;
    }
    let mut counts = [0u8; 7];
    for &d in dice {
        counts[d as usize] += 1;
    }
    best(counts)
}

/// The best way every die in `counts` counts.
fn best(counts: [u8; 7]) -> Option<u32> {
    if counts.iter().all(|&c| c == 0) {
        return Some(0);
    }
    let mut out: Option<u32> = None;
    let mut try_take = |take: &[(usize, u8)], value: u32| {
        let mut rest = counts;
        for &(face, n) in take {
            if rest[face] < n {
                return;
            }
            rest[face] -= n;
        }
        if let Some(r) = best(rest) {
            out = Some(out.map_or(value + r, |o| o.max(value + r)));
        }
    };
    // Runs.
    let run = |a: usize, b: usize| (a..=b).map(|f| (f, 1u8)).collect::<Vec<_>>();
    try_take(&run(1, 6), 1500);
    try_take(&run(1, 5), 500);
    try_take(&run(2, 6), 750);
    // Kinds: three and more of a face, each past three doubling.
    for (face, &have) in counts.iter().enumerate().skip(1) {
        let base = if face == 1 { 1000 } else { face as u32 * 100 };
        for n in 3..=have {
            try_take(&[(face, n)], base << (n - 3));
        }
    }
    // Single ones and fives.
    try_take(&[(1, 1)], 100);
    try_take(&[(5, 1)], 50);
    out
}

/// Whether anything in a throw scores.
pub fn scores_any(roll: &[u8]) -> bool {
    best_keep(roll).is_some()
}

/// Every way to set aside dice from a throw that all count: (indices, score).
pub fn keeps(roll: &[u8]) -> Vec<(Vec<usize>, u32)> {
    let n = roll.len().min(DICE);
    let mut out = Vec::new();
    for mask in 1u32..(1 << n) {
        let picks: Vec<usize> = (0..n).filter(|i| mask & (1 << i) != 0).collect();
        let dice: Vec<u8> = picks.iter().map(|&i| roll[i]).collect();
        if let Some(s) = score(&dice)
            && s > 0
        {
            out.push((picks, s));
        }
    }
    out
}

/// The highest-scoring dice to set aside from a throw (fewest dice on a tie), if any score.
pub fn best_keep(roll: &[u8]) -> Option<(Vec<usize>, u32)> {
    keeps(roll)
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.len().cmp(&a.0.len())))
}

/// The chance a throw of `n` dice scores nothing.
pub fn bust_chance(n: usize) -> f32 {
    [1.0, 0.667, 0.444, 0.278, 0.157, 0.077, 0.023][n.min(DICE)]
}

/// Where a game stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    /// The one whose turn it is throws next (or banks, with points made this turn).
    Throw,
    /// Thrown: they set aside dice that score.
    Choose,
    /// Thrown and nothing scored: the turn is lost.
    Bust,
    /// Someone reached the target.
    Won(usize),
}

/// A game of Bones between the player (0) and someone (1).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Game {
    pub target: u32,
    pub stake: u32,
    pub banked: [u32; 2],
    /// Whose turn: 0 the player, 1 the other.
    pub turn: usize,
    /// The last throw (the dice not set aside).
    pub roll: Vec<u8>,
    /// Set aside this turn (all counting), since the last hot dice.
    pub kept: Vec<u8>,
    /// Made this turn so far.
    pub turn_points: u32,
    pub stage: Stage,
    rng: Rng,
}

impl Game {
    pub fn new(target: u32, stake: u32, seed: u64, first: usize) -> Self {
        Self {
            target: target.max(100),
            stake,
            banked: [0; 2],
            turn: first.min(1),
            roll: Vec::new(),
            kept: Vec::new(),
            turn_points: 0,
            stage: Stage::Throw,
            rng: Rng::new(seed),
        }
    }

    /// Dice the next throw throws: those not set aside (all six after hot dice).
    pub fn free(&self) -> usize {
        DICE - self.kept.len()
    }

    /// Whether the one whose turn it is may bank now.
    pub fn can_bank(&self) -> bool {
        self.stage == Stage::Throw && self.turn_points > 0
    }

    /// Throws the free dice (`weights`: one die of the thrower's loaded, if any: the chance
    /// its face is a one). A throw where nothing scores is a bust.
    pub fn throw(&mut self, loaded: Option<f32>) -> Result<&[u8], String> {
        if self.stage != Stage::Throw {
            return Err("not the time to throw".into());
        }
        let n = self.free();
        self.roll = (0..n)
            .map(|i| match loaded {
                Some(p) if i == 0 && self.rng.f() < p => 1,
                _ => 1 + (self.rng.f() * 6.0).min(5.999) as u8,
            })
            .collect();
        self.stage = if scores_any(&self.roll) {
            Stage::Choose
        } else {
            Stage::Bust
        };
        Ok(&self.roll)
    }

    /// Sets aside the dice at `picks` of the last throw; they must all count. All six set
    /// aside: the next throw is all six again.
    pub fn keep(&mut self, picks: &[usize]) -> Result<u32, String> {
        if self.stage != Stage::Choose {
            return Err("nothing thrown to set aside".into());
        }
        let mut picks = picks.to_vec();
        picks.sort_unstable();
        picks.dedup();
        if picks.iter().any(|&i| i >= self.roll.len()) {
            return Err("no such die".into());
        }
        let dice: Vec<u8> = picks.iter().map(|&i| self.roll[i]).collect();
        let s = score(&dice)
            .filter(|&s| s > 0)
            .ok_or("every die set aside must score")?;
        self.turn_points += s;
        self.kept.extend(dice);
        for &i in picks.iter().rev() {
            self.roll.remove(i);
        }
        if self.kept.len() >= DICE {
            self.kept.clear();
        }
        self.stage = Stage::Throw;
        Ok(s)
    }

    /// Banks the turn's points: a win at the target, else the other's turn.
    pub fn bank(&mut self) -> Result<u32, String> {
        if !self.can_bank() {
            return Err("nothing to bank".into());
        }
        let got = self.turn_points;
        self.banked[self.turn] += got;
        if self.banked[self.turn] >= self.target {
            self.stage = Stage::Won(self.turn);
        } else {
            self.next();
        }
        Ok(got)
    }

    /// After a bust: the other's turn.
    pub fn pass(&mut self) {
        if self.stage == Stage::Bust {
            self.next();
        }
    }

    fn next(&mut self) {
        self.turn = 1 - self.turn;
        self.turn_points = 0;
        self.kept.clear();
        self.roll.clear();
        self.stage = Stage::Throw;
    }

    pub fn winner(&self) -> Option<usize> {
        match self.stage {
            Stage::Won(w) => Some(w),
            _ => None,
        }
    }
}

/// What someone of `nerve` does with a throw: the dice to set aside, and whether to bank
/// after (else throw on). `None` on a bust.
pub fn plan(game: &Game, nerve: f32) -> Option<(Vec<usize>, bool)> {
    if game.stage != Stage::Choose {
        return None;
    }
    let me = game.turn;
    let other = game.banked[1 - me];
    let mine = game.banked[me];
    let nerve = nerve.clamp(0.0, 1.0);
    // What throwing on with `left` dice is worth, roughly: more dice, more to make.
    let worth = |left: usize| [0.0, 25.0, 50.0, 90.0, 150.0, 220.0, 400.0][left.min(DICE)];
    let free = game.roll.len();
    let mut choice: Option<(Vec<usize>, u32, f32)> = None;
    for (picks, s) in keeps(&game.roll) {
        let kept = game.kept.len() + picks.len();
        let left = if kept >= DICE {
            DICE
        } else {
            free - picks.len()
        };
        let value = s as f32 + worth(left) * (0.4 + 0.9 * nerve);
        if choice.as_ref().is_none_or(|c| value > c.2) {
            choice = Some((picks, s, value));
        }
    }
    let (picks, s, _) = choice?;
    let points = game.turn_points + s;
    let kept = game.kept.len() + picks.len();
    let left = if kept >= DICE {
        DICE
    } else {
        free - picks.len()
    };
    // Bank at enough for the dice left (bolder: later); always when it wins; chasing a
    // leader near the end, throw on longer.
    let base = [0.0, 250.0, 300.0, 400.0, 650.0, 1100.0, 2500.0][left];
    let mut enough = base * (0.55 + 0.9 * nerve);
    if other >= game.target * 3 / 4 && mine + points < other {
        enough *= 1.6;
    }
    let bank = mine + points >= game.target || points as f32 >= enough;
    Some((picks, bank))
}

/// The `rpg.dice` call: who plays where.
pub fn api_dice(records: &RpgRecords, args: &Value) -> Value {
    let place = args.get("place").and_then(Value::as_str);
    let list: Vec<Value> = records
        .dice_players
        .values()
        .filter(|p| place.is_none_or(|w| p.place == w))
        .map(|p| {
            json!({"id": p.id, "name": p.name, "person": p.person, "place": p.place,
                   "stakes": p.stakes, "target": p.target, "nerve": p.nerve})
        })
        .collect();
    json!({"players": list})
}

/// Problems with the dice players: stakes upside down, targets too low to play to (who they
/// are is the game's people records, checked there).
pub fn check(records: &RpgRecords) -> Vec<String> {
    let mut out = Vec::new();
    for p in records.dice_players.values() {
        if p.stakes[0] == 0 || p.stakes[1] < p.stakes[0] {
            out.push(format!("dice player '{}': stakes {:?}", p.id, p.stakes));
        }
        if p.target < 500 {
            out.push(format!("dice player '{}': target {}", p.id, p.target));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scoring_counts_ones_fives_kinds_and_runs() {
        assert_eq!(score(&[1]), Some(100));
        assert_eq!(score(&[5]), Some(50));
        assert_eq!(score(&[1, 5]), Some(150));
        assert_eq!(score(&[2]), None, "a lone two doesn't count");
        assert_eq!(score(&[1, 2]), None, "every die set aside must count");
        assert_eq!(score(&[2, 2, 2]), Some(200));
        assert_eq!(score(&[1, 1, 1]), Some(1000));
        assert_eq!(score(&[4, 4, 4, 4]), Some(800));
        assert_eq!(score(&[6, 6, 6, 6, 6, 6]), Some(4800));
        assert_eq!(score(&[1, 2, 3, 4, 5]), Some(500));
        assert_eq!(score(&[2, 3, 4, 5, 6]), Some(750));
        assert_eq!(score(&[1, 2, 3, 4, 5, 6]), Some(1500));
        // The run and a spare one beside it.
        assert_eq!(score(&[1, 1, 2, 3, 4, 5]), Some(600));
        // Three fives and a one.
        assert_eq!(score(&[5, 5, 5, 1]), Some(600));
        assert!(!scores_any(&[2, 3, 4, 6, 6, 2]));
        let (picks, s) = best_keep(&[3, 1, 3, 5, 3, 2]).unwrap();
        assert_eq!(s, 450);
        assert_eq!(picks.len(), 5);
    }

    #[test]
    fn a_turn_sets_aside_banks_busts_and_hot_dice_throw_all_six_again() {
        let mut g = Game::new(2000, 20, 7, 0);
        assert!(g.keep(&[0]).is_err() && g.bank().is_err());
        // Throw till something scores, set aside the best, bank.
        let mut seed = 0;
        loop {
            g = Game::new(2000, 20, seed, 0);
            g.throw(None).unwrap();
            if g.stage == Stage::Choose {
                break;
            }
            seed += 1;
        }
        let (picks, s) = best_keep(&g.roll).unwrap();
        assert_eq!(g.keep(&picks).unwrap(), s);
        assert_eq!(g.turn_points, s);
        assert!(g.can_bank());
        assert_eq!(g.bank().unwrap(), s);
        assert_eq!((g.banked[0], g.turn), (s, 1));
        // A bust loses the turn's points and passes.
        g.turn_points = 300;
        g.stage = Stage::Bust;
        g.pass();
        assert_eq!((g.turn, g.turn_points, g.stage), (0, 0, Stage::Throw));
        // Hot dice: all six set aside, all six thrown again.
        g.stage = Stage::Choose;
        g.roll = vec![1, 2, 3, 4, 5, 6];
        assert_eq!(g.keep(&[0, 1, 2, 3, 4, 5]).unwrap(), 1500);
        assert_eq!(g.free(), 6);
        // Reaching the target wins.
        g.banked[0] = 1900;
        g.bank().unwrap();
        assert_eq!(g.winner(), Some(0));
    }

    #[test]
    fn a_bold_player_throws_on_where_a_cautious_one_banks() {
        let mut g = Game::new(4000, 20, 1, 1);
        g.stage = Stage::Choose;
        g.roll = vec![5, 2, 3, 3, 6, 6];
        g.turn_points = 650;
        g.kept = vec![];
        let (picks, bank_cautious) = plan(&g, 0.0).unwrap();
        assert_eq!(picks.len(), 1);
        let (_, bank_bold) = plan(&g, 1.0).unwrap();
        assert!(bank_cautious && !bank_bold, "650 + 50 with five dice left");
        // Whatever the nerve, a winning bank is taken.
        g.banked[1] = 3700;
        assert!(plan(&g, 1.0).unwrap().1);
        // Many games between the two: both finish, neither is hopeless.
        let mut wins = [0; 2];
        for seed in 0..300 {
            let mut g = Game::new(2000, 10, seed, (seed % 2) as usize);
            let nerve = [0.15, 0.85];
            let mut turns = 0;
            while g.winner().is_none() && turns < 2000 {
                turns += 1;
                match g.stage {
                    Stage::Throw => {
                        g.throw(None).unwrap();
                    }
                    Stage::Bust => g.pass(),
                    Stage::Choose => {
                        let (picks, bank) = plan(&g, nerve[g.turn]).unwrap();
                        g.keep(&picks).unwrap();
                        if bank {
                            g.bank().unwrap();
                        }
                    }
                    Stage::Won(_) => {}
                }
            }
            wins[g.winner().expect("a game ends")] += 1;
        }
        assert!(wins[0] > 60 && wins[1] > 60, "{wins:?}");
    }

    #[test]
    fn the_players_load_and_play_where_people_drink() {
        let r = RpgRecords::base();
        assert!(check(&r).is_empty(), "{:?}", check(&r));
        assert!(r.dice_players.len() >= 3);
        assert!(r.dice_players.values().any(|p| p.place == "tavern.common"));
        let v = api_dice(&r, &json!({"place": "tavern.common"}));
        assert!(!v["players"].as_array().unwrap().is_empty());
    }
}
