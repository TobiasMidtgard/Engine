//! The merchants' calendar (wiki lore/calendar.md; engine-design/rpg-gap-plan/calendar-rpg.md):
//! the names the game gives the engine's [`GameClock`] days.
//!
//! * **The week** of seven: five working days named for the seals, a market day and a rest day,
//!   counted from [`GameClock::weekday`] (0 = the game's first day), the same count the NPC
//!   days keep (their rest day is the 7th).
//! * **The year**: twelve months of thirty days in four seasons, then the Five Quiet Days that
//!   belong to no month. The sky counts the day of the year from what would be the first of
//!   January (80 = the spring equinox), so the merchants' year starts on the first of Thaw at
//!   [`CalendarDef::year_start`] (59, the first of March): the game's first day is the 22nd of
//!   Thaw. Years are the Ascent's ([`CalendarDef::first_year`]).
//! * **Bells**: first bell at sunrise, noon bell, dusk bell at sunset, last bell at midnight.
//! * **Days that change the world**: on market day every merchant's shelves and purse refill at
//!   first bell (on top of the two-day restock); on the rest day the shops shut (inns, the
//!   caravanserai and temples keep open); festivals ([`FestivalDef`]) shut trades, change prices
//!   or open doors where they are kept. A new day is told at first bell (a toast on a market or
//!   rest day or a festival) and to the story (`day_begins`).

use engine_core::prelude::*;
use engine_world::GameClock;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{RpgEvent, RpgEvents, RpgRecords};

/// Days in a month.
pub const MONTH_DAYS: u32 = 30;

/// A day of the week.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DayDef {
    pub name: String,
    /// The seal it is named for (empty for market and rest day).
    pub named_for: String,
    /// What happens on it (the wiki's line).
    pub line: String,
    /// Shelves and purses refill at first bell.
    pub market: bool,
    /// Shops shut, temples open.
    pub rest: bool,
}

/// A month: its name and season.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MonthDef {
    pub name: String,
    pub season: String,
}

/// The calendar record (kind `calendar`; the game keeps one, `merchants`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarDef {
    pub id: String,
    pub name: String,
    pub weekdays: Vec<DayDef>,
    pub months: Vec<MonthDef>,
    /// The Five Quiet Days after the last month, one per seal.
    pub quiet_days: Vec<String>,
    /// The sky's day of the year (0 = 1 January) the first day of the first month falls on.
    pub year_start: f64,
    /// The year (of the Ascent) the game begins in.
    pub first_year: u64,
    /// What the years are counted from, for the long date ("of the Ascent").
    pub era: String,
    /// Merchant kinds (their people's talk tags) that keep open on the rest day.
    pub rest_open: Vec<String>,
    /// The bells' names: sunrise, noon, sunset, midnight.
    pub bells: Vec<String>,
}

impl Default for CalendarDef {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            weekdays: Vec::new(),
            months: Vec::new(),
            quiet_days: Vec::new(),
            year_start: 59.0,
            first_year: 420,
            era: String::new(),
            rest_open: Vec::new(),
            bells: Vec::new(),
        }
    }
}

/// When a festival falls.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct When {
    /// The month's name; with `day` 0, the whole month's last day.
    pub month: String,
    /// 1..30; 0 with a month: its last day.
    pub day: u32,
    /// 1..5: one of the Quiet Days (0 none; with `every_years`, all five).
    pub quiet: u32,
    /// Only every this many years (the Restriking's seventh); 0 every year.
    pub every_years: u32,
}

/// What a festival does where it is kept.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Effect {
    /// `shut` (these trades don't open), `prices` (a factor on what they sell), `free_room`
    /// (inns give the night free), `open_doors`, `thieves` (the watch is thin): the last two are
    /// facts for the story and the NPC minds.
    pub kind: String,
    /// Merchant kinds (talk tags) it touches; empty or "*": all.
    pub trades: Vec<String>,
    /// Item categories a `prices` factor touches (empty: all).
    pub categories: Vec<String>,
    pub factor: f32,
}

/// A festival record (kind `festival`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FestivalDef {
    pub id: String,
    pub name: String,
    /// The city that keeps it (its name), or "*" for everywhere a guild has a lodge.
    pub city: String,
    /// Regions it is kept in (empty with city "*": everywhere).
    pub regions: Vec<String>,
    pub when: When,
    /// The wiki's line: what happens.
    pub line: String,
    pub effects: Vec<Effect>,
}

impl FestivalDef {
    /// Kept in `region` ("the Valley")?
    pub fn kept_in(&self, region: &str) -> bool {
        if self.regions.is_empty() {
            self.city == "*"
        } else {
            self.regions.iter().any(|r| r == region || r == "*")
        }
    }
}

/// A day in the calendar.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Date {
    /// The game's day (0 = the first).
    pub day: u64,
    pub year: u64,
    /// 0..12 for a month, None in the Quiet Days.
    pub month: Option<usize>,
    /// 1..30 in a month, 1..5 in the Quiet Days.
    pub day_of_month: u32,
    /// 0..7, [`GameClock::weekday`].
    pub weekday: usize,
    /// Day of the merchants' year, 0..365.
    pub day_of_year: u32,
}

/// The calendar the game keeps (the first `calendar` record), or the wiki's if none loaded.
pub fn calendar(records: &RpgRecords) -> CalendarDef {
    records
        .calendars
        .values()
        .next()
        .cloned()
        .unwrap_or_else(wiki_calendar)
}

/// The wiki's calendar, for a world without records.
pub fn wiki_calendar() -> CalendarDef {
    let day = |name: &str, seal: &str, market: bool, rest: bool| DayDef {
        name: name.into(),
        named_for: seal.into(),
        line: String::new(),
        market,
        rest,
    };
    let months = [
        ("Thaw", "spring"),
        ("Sowing", "spring"),
        ("Greening", "spring"),
        ("Highgrass", "summer"),
        ("Longday", "summer"),
        ("Haying", "summer"),
        ("Reaping", "autumn"),
        ("Russet", "autumn"),
        ("Fogfall", "autumn"),
        ("Frostmark", "winter"),
        ("Deepnight", "winter"),
        ("Coldwake", "winter"),
    ];
    CalendarDef {
        id: "merchants".into(),
        name: "The merchants' calendar".into(),
        weekdays: vec![
            day("Clayday", "the Clay Seal", false, false),
            day("Copperday", "the Copper Seal", false, false),
            day("Silverday", "the Silver Seal", false, false),
            day("Goldday", "the Gold Seal", false, false),
            day("Glassday", "the Glass Seal", false, false),
            day("Market day", "", true, false),
            day("Rest day", "", false, true),
        ],
        months: months
            .iter()
            .map(|(n, s)| MonthDef {
                name: (*n).into(),
                season: (*s).into(),
            })
            .collect(),
        quiet_days: ["Clay", "Copper", "Silver", "Gold", "Glass"]
            .iter()
            .map(|s| format!("the Quiet Day of {s}"))
            .collect(),
        era: "of the Ascent".into(),
        rest_open: vec!["innkeeper".into(), "caravan_master".into(), "healer".into()],
        bells: ["first bell", "noon bell", "dusk bell", "last bell"]
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
        ..Default::default()
    }
}

impl CalendarDef {
    fn year_days(&self) -> u32 {
        (self.months.len() as u32 * MONTH_DAYS + self.quiet_days.len() as u32).max(1)
    }

    /// The date of the clock's day.
    pub fn date(&self, clock: &GameClock) -> Date {
        self.date_of(clock.day(), clock.first_day_of_year)
    }

    /// The date of game day `day` (0 = the first) for a game whose first day falls on the
    /// sky's `first_day_of_year`.
    pub fn date_of(&self, day: u64, first_day_of_year: f64) -> Date {
        self.date_at(day as i64, first_day_of_year)
    }

    /// [`Self::date_of`] for any game day, before the first too (a calendar screen's month
    /// starts before the game did); `day` is 0 for those.
    pub fn date_at(&self, day: i64, first_day_of_year: f64) -> Date {
        let n = i64::from(self.year_days());
        // Days since the first of Thaw of the first year.
        let since = (first_day_of_year - self.year_start).floor() as i64 + day;
        let year = self.first_year as i64 + since.div_euclid(n);
        let doy = since.rem_euclid(n) as u32;
        let in_months = self.months.len() as u32 * MONTH_DAYS;
        let (month, day_of_month) = if doy < in_months {
            (Some((doy / MONTH_DAYS) as usize), doy % MONTH_DAYS + 1)
        } else {
            (None, doy - in_months + 1)
        };
        Date {
            day: day.max(0) as u64,
            year: year.max(0) as u64,
            month,
            day_of_month,
            weekday: day.rem_euclid(self.weekdays.len().max(1) as i64) as usize,
            day_of_year: doy,
        }
    }

    pub fn weekday(&self, d: &Date) -> Option<&DayDef> {
        self.weekdays.get(d.weekday)
    }

    pub fn month_name(&self, d: &Date) -> &str {
        d.month
            .and_then(|m| self.months.get(m))
            .map_or("", |m| m.name.as_str())
    }

    pub fn season(&self, d: &Date) -> &str {
        match d.month.and_then(|m| self.months.get(m)) {
            Some(m) => &m.season,
            // The Quiet Days end the winter.
            None => "winter",
        }
    }

    /// "Clayday, the 22nd of Thaw, 420" (or "Rest day, the Quiet Day of Gold, 420").
    pub fn words(&self, d: &Date) -> String {
        let wd = self.weekday(d).map_or("", |w| w.name.as_str());
        let day = match d.month {
            Some(_) => format!("the {} of {}", ordinal(d.day_of_month), self.month_name(d)),
            None => self
                .quiet_days
                .get(d.day_of_month.saturating_sub(1) as usize)
                .cloned()
                .unwrap_or_else(|| "a Quiet Day".into()),
        };
        format!("{wd}, {day}, {}", d.year)
    }

    /// The festivals on `d` (all of them, wherever they are kept).
    pub fn festivals<'a>(&self, records: &'a RpgRecords, d: &Date) -> Vec<&'a FestivalDef> {
        records
            .festivals
            .values()
            .filter(|f| self.falls_on(f, d))
            .collect()
    }

    /// Does `f` fall on `d`?
    pub fn falls_on(&self, f: &FestivalDef, d: &Date) -> bool {
        let w = &f.when;
        if w.every_years > 1 && !d.year.is_multiple_of(u64::from(w.every_years)) {
            return false;
        }
        if w.quiet > 0 || (w.month.is_empty() && w.every_years > 0) {
            return d.month.is_none() && (w.quiet == 0 || w.quiet == d.day_of_month);
        }
        let Some(m) = d.month else { return false };
        if self.months.get(m).is_none_or(|md| md.name != w.month) {
            return false;
        }
        let day = if w.day == 0 { MONTH_DAYS } else { w.day };
        d.day_of_month == day
    }
}

/// "1st", "22nd", "13th".
pub fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// First bell (sunrise), game hour, on the sky's day of the year: the day is about 16 hours
/// long at midsummer and 8 at midwinter in the north the Valley lies in.
pub fn first_bell(day_of_year: f64) -> f64 {
    let len = 12.0 + 4.0 * (std::f64::consts::TAU * (day_of_year - 80.0) / 365.0).sin();
    12.0 - len / 2.0
}

/// Dusk bell (sunset), game hour.
pub fn dusk_bell(day_of_year: f64) -> f64 {
    24.0 - first_bell(day_of_year)
}

/// Hours from now till the next first bell (8 without a clock).
pub fn hours_till_first_bell(world: &World) -> f64 {
    let Some(c) = world.get_resource::<GameClock>() else {
        return 8.0;
    };
    let today = first_bell(c.day_of_year());
    let h = c.hour();
    if h < today {
        today - h
    } else {
        24.0 - h + first_bell(c.day_of_year() + 1.0)
    }
}

/// Today's date in the world's clock (None without one).
pub fn today(world: &World) -> Option<(CalendarDef, Date)> {
    let clock = world.get_resource::<GameClock>()?;
    let records = world.get_resource::<RpgRecords>()?;
    let cal = calendar(records);
    let d = cal.date(clock);
    Some((cal, d))
}

/// Why a merchant of `kind` trading in `region` is shut today by the calendar (the rest day, a
/// festival), with the hour they open tomorrow; None if the day doesn't shut them.
pub fn shut_today(world: &World, kind: &str, region: &str) -> Option<(String, f32)> {
    let (cal, d) = today(world)?;
    let records = world.get_resource::<RpgRecords>()?;
    let opens = 7.0;
    for f in cal.festivals(records, &d) {
        if !f.kept_in(region) {
            continue;
        }
        if f.effects
            .iter()
            .any(|e| e.kind == "shut" && touches(&e.trades, kind))
        {
            return Some((format!("shut for {}", f.name), opens));
        }
    }
    let wd = cal.weekday(&d)?;
    if wd.rest && !cal.rest_open.iter().any(|k| k == kind) {
        let next = cal
            .weekdays
            .get((d.weekday + 1) % cal.weekdays.len().max(1))
            .map_or("tomorrow", |w| w.name.as_str());
        return Some((
            format!("shut on the {}, open {next}", lower(&wd.name)),
            opens,
        ));
    }
    None
}

/// The factor a merchant of `kind` in `region` sells `category` at today (festivals; 1 none).
pub fn price_factor(world: &World, kind: &str, region: &str, category: &str) -> f32 {
    let Some((cal, d)) = today(world) else {
        return 1.0;
    };
    let Some(records) = world.get_resource::<RpgRecords>() else {
        return 1.0;
    };
    let mut k = 1.0;
    for f in cal.festivals(records, &d) {
        if !f.kept_in(region) {
            continue;
        }
        for e in &f.effects {
            if e.kind == "prices"
                && touches(&e.trades, kind)
                && (e.categories.is_empty() || e.categories.iter().any(|c| c == category))
            {
                k *= e.factor.max(0.0);
            }
        }
    }
    k
}

/// Is a room free at inns in `region` today (a festival)?
pub fn free_room(world: &World, region: &str) -> Option<String> {
    let (cal, d) = today(world)?;
    let records = world.get_resource::<RpgRecords>()?;
    cal.festivals(records, &d)
        .into_iter()
        .find(|f| f.kept_in(region) && f.effects.iter().any(|e| e.kind == "free_room"))
        .map(|f| f.name.clone())
}

/// The game hour of the last market day's first bell at or before `now_h` (game hours since
/// day 0), if any: a merchant who last restocked before it restocks again.
pub fn last_market_bell(world: &World, now_h: f64) -> Option<f64> {
    let clock = world.get_resource::<GameClock>()?;
    let records = world.get_resource::<RpgRecords>()?;
    let cal = calendar(records);
    let week = cal.weekdays.len().max(1) as u64;
    let market = cal.weekdays.iter().position(|w| w.market)? as u64;
    let today = (now_h / 24.0).floor().max(0.0) as u64;
    for back in 0..=week {
        let Some(day) = today.checked_sub(back) else {
            break;
        };
        if day % week != market {
            continue;
        }
        let doy = (clock.first_day_of_year + day as f64).rem_euclid(clock.year_days.max(1.0));
        let bell = day as f64 * 24.0 + first_bell(doy);
        if bell <= now_h {
            return Some(bell);
        }
    }
    None
}

fn touches(trades: &[String], kind: &str) -> bool {
    trades.is_empty() || trades.iter().any(|t| t == "*" || t == kind)
}

fn lower(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The player's calendar memory: the last day told at first bell. Saved.
#[derive(Component, Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Almanac {
    /// The game day last told (a new character's first day is not told).
    pub told_day: Option<u64>,
}

/// At first bell, tells the new day (`Update`): the story always, a toast on a market or rest
/// day or a festival kept where the player is.
pub fn first_bell_rings(
    mut players: Query<(Entity, &mut Almanac)>,
    clock: Option<Res<GameClock>>,
    records: Res<RpgRecords>,
    regions: Option<Res<crate::reputation::Regions>>,
    mut events: ResMut<RpgEvents>,
) {
    let Some(clock) = clock else { return };
    let cal = calendar(&records);
    let d = cal.date(&clock);
    if clock.hour() < first_bell(clock.day_of_year()) {
        return;
    }
    let here = regions.as_ref().map_or("", |r| r.here.as_str());
    for (who, mut a) in &mut players {
        if a.told_day.is_some_and(|t| t >= d.day) {
            continue;
        }
        a.told_day = Some(d.day);
        let wd = cal.weekday(&d).cloned().unwrap_or_default();
        let festivals: Vec<&FestivalDef> = cal
            .festivals(&records, &d)
            .into_iter()
            .filter(|f| here.is_empty() || f.kept_in(here))
            .collect();
        events.push(RpgEvent::DayBegins {
            who,
            date: cal.words(&d),
            weekday: wd.name.clone(),
            market: wd.market,
            rest: wd.rest,
            festivals: festivals.iter().map(|f| f.id.clone()).collect(),
            line: festivals
                .first()
                .map(|f| format!("{}: {}", f.name, f.line))
                .unwrap_or_else(|| wd.line.clone()),
        });
    }
}

/// The calendar's facts for the story: weekday, month, day_of_month, season, quiet_day,
/// market_day, rest_day, festival_<id> (kept where the player is).
pub fn facts(world: &World, f: &mut Map<String, Value>) {
    let Some((cal, d)) = today(world) else { return };
    let records = world.resource::<RpgRecords>();
    let here = world
        .get_resource::<crate::reputation::Regions>()
        .map_or(String::new(), |r| r.here.clone());
    let wd = cal.weekday(&d).cloned().unwrap_or_default();
    f.insert("weekday".into(), json!(d.weekday));
    f.insert("month".into(), json!(d.month.map_or(-1, |m| m as i64)));
    f.insert("day_of_month".into(), json!(d.day_of_month));
    f.insert("year".into(), json!(d.year));
    f.insert("quiet_day".into(), json!(u8::from(d.month.is_none())));
    f.insert("market_day".into(), json!(u8::from(wd.market)));
    f.insert("rest_day".into(), json!(u8::from(wd.rest)));
    for fest in cal.festivals(records, &d) {
        if here.is_empty() || fest.kept_in(&here) {
            f.insert(format!("festival_{}", fest.id), json!(1));
        }
    }
}

/// `rpg.date`'s answer.
pub fn date_json(world: &World) -> Value {
    let Some((cal, d)) = today(world) else {
        return json!({"ok": false, "why": "no game clock"});
    };
    let records = world.resource::<RpgRecords>();
    let wd = cal.weekday(&d).cloned().unwrap_or_default();
    let doy = world
        .get_resource::<GameClock>()
        .map_or(80.0, |c| c.day_of_year());
    json!({
        "words": cal.words(&d),
        "day": d.day, "year": d.year, "era": cal.era,
        "weekday": wd.name, "weekday_index": d.weekday,
        "month": cal.month_name(&d), "month_index": d.month,
        "day_of_month": d.day_of_month, "season": cal.season(&d),
        "quiet_day": d.month.is_none(),
        "market_day": wd.market, "rest_day": wd.rest,
        "first_bell": first_bell(doy), "dusk_bell": dusk_bell(doy),
        "festivals": cal.festivals(records, &d).iter().map(|f| json!({
            "id": f.id, "name": f.name, "city": f.city, "line": f.line,
        })).collect::<Vec<_>>(),
    })
}

/// `rpg.calendar`: the month round `month` (default this one) for a calendar screen: each day
/// with its weekday and festivals.
pub fn month_json(world: &World, month: Option<usize>) -> Value {
    let Some((cal, d)) = today(world) else {
        return json!({"ok": false, "why": "no game clock"});
    };
    let records = world.resource::<RpgRecords>();
    let first_doy = world
        .get_resource::<GameClock>()
        .map_or(80.0, |c| c.first_day_of_year);
    let m = month.or(d.month);
    let in_months = cal.months.len() as u32 * MONTH_DAYS;
    let (start, len) = match m {
        Some(m) => (m as u32 * MONTH_DAYS, MONTH_DAYS),
        None => (in_months, cal.quiet_days.len() as u32),
    };
    // The game day the shown month starts on (this year's).
    let base = d.day as i64 - i64::from(d.day_of_year) + i64::from(start);
    let days: Vec<Value> = (0..len)
        .map(|i| {
            let day = base + i64::from(i);
            let dd = cal.date_at(day, first_doy);
            json!({
                "day_of_month": dd.day_of_month,
                "weekday": cal.weekday(&dd).map_or("", |w| w.name.as_str()),
                "today": day == d.day as i64,
                "festivals": cal.festivals(records, &dd).iter()
                    .map(|f| f.name.clone()).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "month": m.and_then(|m| cal.months.get(m)).map_or("The Five Quiet Days", |m| m.name.as_str()),
        "season": m.and_then(|m| cal.months.get(m)).map_or("winter", |m| m.season.as_str()),
        "year": d.year,
        "days": days,
    })
}

pub fn register(app: &mut App) {
    use engine_world::SaveAppExt;
    app.register_component::<Almanac>("The player's calendar memory: the last day told.")
        .save_component::<Almanac>();
    app.add_systems(Update, first_bell_rings.in_set(UpdateSet::Logic));
    app.register_api(
        "rpg.date",
        "Today in the merchants' calendar: {words (\"Clayday, the 22nd of Thaw, 420\"), \
         weekday, month, day_of_month, season, year, quiet_day, market_day, rest_day, \
         first_bell, dusk_bell, festivals}.",
        "{}",
        |world, _args| Ok(date_json(world)),
    );
    app.register_api(
        "rpg.calendar",
        "A month of the merchants' calendar for a calendar screen: {month?: 0..11 (or -1 for \
         the Quiet Days; default this month)} -> {month, season, year, days: [{day_of_month, \
         weekday, today, festivals}]}.",
        r#"{"month": 1}"#,
        |world, args| {
            let m = match args.get("month").and_then(Value::as_i64) {
                Some(m) if m < 0 => None,
                Some(m) => Some(m as usize),
                None => crate::calendar::today(world).and_then(|(_, d)| d.month),
            };
            Ok(month_json(world, m))
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_day_is_clayday_the_22nd_of_thaw() {
        let cal = wiki_calendar();
        let d = cal.date_of(0, 80.0);
        assert_eq!(cal.words(&d), "Clayday, the 22nd of Thaw, 420");
        assert_eq!(cal.season(&d), "spring");
        // Nine days on: the end of the month, then Sowing.
        assert_eq!(
            cal.words(&cal.date_of(8, 80.0)),
            "Copperday, the 30th of Thaw, 420"
        );
        assert_eq!(
            cal.words(&cal.date_of(9, 80.0)),
            "Silverday, the 1st of Sowing, 420"
        );
        assert!(cal.weekday(&cal.date_of(5, 80.0)).unwrap().market);
        // The last of Coldwake, the Quiet Days, and a new year at the first of Thaw.
        let last = 360 - 21 - 1;
        assert_eq!(cal.month_name(&cal.date_of(last, 80.0)), "Coldwake");
        let q = cal.date_of(last + 3, 80.0);
        assert_eq!(q.month, None);
        assert!(
            cal.words(&q).contains("the Quiet Day of Silver"),
            "{}",
            cal.words(&q)
        );
        assert_eq!(
            cal.words(&cal.date_of(365 - 21, 80.0)).split(", ").nth(1),
            Some("the 1st of Thaw")
        );
        assert_eq!(cal.date_of(365 - 21, 80.0).year, 421);
        assert_eq!(ordinal(11), "11th");
        assert_eq!(ordinal(23), "23rd");
        assert!((first_bell(172.0) - 4.0).abs() < 0.1 && (first_bell(355.0) - 8.0).abs() < 0.1);
    }
}
