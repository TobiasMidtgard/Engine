//! The game's clock and calendar: what day it is and what hour, for everything that keeps a
//! schedule (people going to work and to bed, shops opening, crops growing, the sun).
//!
//! A game that keeps time inserts [`GameClock`]; the engine advances it every frame by world
//! time × [`GameClock::timescale`] (so a paused game or bullet time slows it too), and the
//! weather's sky follows it: the sun stands where the clock says. Without one, nothing changes:
//! the sky keeps its own clock, as in the showcase.
//!
//! Waiting and sleeping jump the clock: anyone writes a [`WaitRequest`] (the wait menu, a bed,
//! a script) and the clock jumps at the start of the next frame and writes [`TimeSkipped`], so
//! every module whose state runs on game time catches up at once instead of simulating the
//! skipped hours: an NPC goes where its schedule puts it, crops ripen, a shop restocks. This is
//! the shape of Bethesda's games (a 1:20 or 1:30 timescale; the wait menu; NPCs re-evaluating
//! their packages after a wait) and of Kingdom Come: Deliverance's skip-time.
//!
//! The calendar's names (weeks, months, festivals) belong to the game; the clock counts days
//! from the game's first, and maps them onto the year with [`GameClock::first_day_of_year`].
//!
//! Script and console: `clock.get`, `clock.set`, `clock.wait`.

use engine_core::prelude::*;
use serde_json::json;

/// Seconds in a game day.
pub const DAY_S: f64 = 86_400.0;
/// Seconds in a game hour.
pub const HOUR_S: f64 = 3_600.0;

/// The game's time: days since the game began and the hour of the day. Saved with the game.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameClock {
    /// Game seconds since midnight before the game's first day (day 0). Kept in f64, so it is
    /// exact to well under a millisecond for longer than anyone will play.
    pub seconds: f64,
    /// Game seconds per world second. 30 makes a day last 48 minutes (Oblivion's rate; Skyrim
    /// uses 20); 1 is real time; 0 stops the clock.
    pub timescale: f64,
    /// Day of the year (0-based) the game's first day falls on: seasons, the sun's height, the
    /// length of the day. 80 is the spring equinox in the north.
    pub first_day_of_year: f64,
    /// Days in a year (365: twelve months of 30 days and five more).
    pub year_days: f64,
}

impl Default for GameClock {
    fn default() -> Self {
        Self {
            seconds: 8.0 * HOUR_S,
            timescale: 30.0,
            first_day_of_year: 80.0,
            year_days: 365.0,
        }
    }
}

impl GameClock {
    /// A clock standing at `hour` on `day` (0 = the game's first), running at the default
    /// timescale.
    pub fn at(day: u64, hour: f64) -> Self {
        Self {
            seconds: day as f64 * DAY_S + hour.clamp(0.0, 24.0) * HOUR_S,
            ..Default::default()
        }
    }

    /// Whole days since the game began (0 on the first day).
    pub fn day(&self) -> u64 {
        (self.seconds.max(0.0) / DAY_S).floor() as u64
    }

    /// Game hours since midnight before the first day: never goes back, so "hours until a job
    /// resets" and "days since you were last here" are differences of it.
    pub fn total_hours(&self) -> f64 {
        self.seconds / HOUR_S
    }

    /// The hour of the day, 0..24 (12.5 is half past noon).
    pub fn hour(&self) -> f64 {
        self.seconds.max(0.0).rem_euclid(DAY_S) / HOUR_S
    }

    /// Days since the game began, with the fraction of today (2.5 = noon on the third day).
    pub fn days(&self) -> f64 {
        self.seconds.max(0.0) / DAY_S
    }

    /// Day of the year, 0..`year_days`, with the fraction of today: what the sky and the
    /// seasons read.
    pub fn day_of_year(&self) -> f64 {
        (self.first_day_of_year + self.days()).rem_euclid(self.year_days.max(1.0))
    }

    /// Years since the game began (0 in the first year).
    pub fn year(&self) -> u64 {
        ((self.first_day_of_year + self.days()) / self.year_days.max(1.0)).floor() as u64
    }

    /// The day of the week, 0..`days_per_week` (0 = the weekday of the game's first day).
    pub fn weekday(&self, days_per_week: u64) -> u64 {
        self.day() % days_per_week.max(1)
    }

    /// Hours from now until the clock next reads `hour` (0 when it reads it now; at most 24).
    /// "Wait until morning" is `WaitRequest { hours: clock.hours_until(6.0) }`.
    pub fn hours_until(&self, hour: f64) -> f64 {
        (hour - self.hour()).rem_euclid(24.0)
    }

    /// Is the hour within `from..to`? Wraps past midnight when `to < from` (a night watch from
    /// 22 to 6); `from == to` is the whole day.
    pub fn is_between(&self, from: f64, to: f64) -> bool {
        hour_in(self.hour(), from, to)
    }

    /// Game seconds that pass in `world_seconds` of world time.
    pub fn game_seconds(&self, world_seconds: f64) -> f64 {
        world_seconds * self.timescale.max(0.0)
    }

    /// Set the hour, keeping the day.
    pub fn set_hour(&mut self, hour: f64) {
        self.seconds = self.day() as f64 * DAY_S + hour.rem_euclid(24.0) * HOUR_S;
    }
}

/// Is `hour` within `from..to` on a 24-hour clock, wrapping past midnight when `to < from`?
/// `from == to` is the whole day. Schedules ([`crate::UseSpot::hours`]) use it.
pub fn hour_in(hour: f64, from: f64, to: f64) -> bool {
    let (h, a, b) = (
        hour.rem_euclid(24.0),
        from.rem_euclid(24.0),
        to.rem_euclid(24.0),
    );
    if a == b {
        true
    } else if a < b {
        h >= a && h < b
    } else {
        h >= a || h < b
    }
}

/// Jump the clock forward: the player waits, sleeps, rides a cart, sits through a cutscene.
/// The jump happens at the start of the next frame (`PreUpdate`), then [`TimeSkipped`] says
/// so. Whoever sends it checks first that waiting is allowed (no enemies near, not falling).
#[derive(Message, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WaitRequest {
    /// Game hours to skip (at most a year at once; zero or less does nothing).
    pub hours: f64,
}

/// The clock jumped ahead without the time being played: modules on game time catch up now
/// (place NPCs where their schedules put them, grow crops, restock shops, dry the ground),
/// in `Update` of the frame the jump happened.
#[derive(Message, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimeSkipped {
    /// Game hours skipped.
    pub hours: f64,
    /// [`GameClock::seconds`] before and after the jump.
    pub from_s: f64,
    pub to_s: f64,
}

/// Longest single jump, hours (a year).
const MAX_SKIP_H: f64 = 365.0 * 24.0;

/// Advance the clock by world time, then apply the waits asked for (each one its own
/// [`TimeSkipped`]).
pub fn advance_clock_system(
    time: Res<Time>,
    mut clock: ResMut<GameClock>,
    mut waits: MessageReader<WaitRequest>,
    mut skipped: MessageWriter<TimeSkipped>,
) {
    let dt = clock.game_seconds(time.delta_secs_f64());
    if dt > 0.0 && dt.is_finite() {
        clock.seconds += dt;
    }
    for w in waits.read() {
        if w.hours.is_nan() || w.hours <= 0.0 {
            continue;
        }
        let hours = w.hours.min(MAX_SKIP_H);
        let from_s = clock.seconds;
        clock.seconds += hours * HOUR_S;
        skipped.write(TimeSkipped {
            hours,
            from_s,
            to_s: clock.seconds,
        });
    }
}

fn clock_json(c: &GameClock) -> serde_json::Value {
    json!({
        "day": c.day(), "hour": c.hour(), "day_of_year": c.day_of_year(), "year": c.year(),
        "timescale": c.timescale, "seconds": c.seconds,
    })
}

fn num(args: &serde_json::Value, key: &str) -> Result<Option<f64>, String> {
    match args.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => v
            .as_f64()
            .filter(|v| v.is_finite())
            .map(Some)
            .ok_or_else(|| format!("\"{key}\" must be a number")),
    }
}

const NO_CLOCK: &str =
    "this game keeps no GameClock (the showcase's sky runs its own: weather.time)";

pub(crate) fn register(app: &mut App) {
    app.add_message::<WaitRequest>()
        .add_message::<TimeSkipped>()
        .register_resource::<GameClock>(
            "The game's clock: seconds since midnight before day 0, timescale (game seconds \
             per world second; 30 = a 48-minute day), first_day_of_year, year_days.",
        )
        .add_systems(
            PreUpdate,
            advance_clock_system.run_if(resource_exists::<GameClock>),
        )
        .register_api(
            "clock.get",
            "The game's day (0 = the first), hour (0-24), day of the year, year and timescale.",
            "{}",
            |world, _| {
                let c = world
                    .get_resource::<GameClock>()
                    .ok_or_else(|| NO_CLOCK.to_string())?;
                Ok(clock_json(c))
            },
        )
        .register_api(
            "clock.set",
            "Set the clock without skipping time (nobody catches up): day, hour, timescale \
             (0 stops time). Use clock.wait to pass time.",
            r#"{"day": 3, "hour": 18.5, "timescale": 30}"#,
            |world, args| {
                let day = num(&args, "day")?;
                let hour = num(&args, "hour")?;
                let scale = num(&args, "timescale")?;
                let mut c = world
                    .get_resource_mut::<GameClock>()
                    .ok_or_else(|| NO_CLOCK.to_string())?;
                if let Some(d) = day {
                    let h = c.hour();
                    c.seconds = d.max(0.0).floor() * DAY_S + h * HOUR_S;
                }
                if let Some(h) = hour {
                    c.set_hour(h);
                }
                if let Some(s) = scale {
                    c.timescale = s.clamp(0.0, 100_000.0);
                }
                Ok(clock_json(&c))
            },
        )
        .register_api(
            "clock.wait",
            "Pass time as waiting or sleeping does: hours, or until (an hour of the day). \
             Modules catch up next frame (NPCs, crops, shops).",
            r#"{"hours": 8} or {"until": 6.0}"#,
            |world, args| {
                let c = *world
                    .get_resource::<GameClock>()
                    .ok_or_else(|| NO_CLOCK.to_string())?;
                let hours = match (num(&args, "hours")?, num(&args, "until")?) {
                    (Some(h), _) => h,
                    (None, Some(u)) => c.hours_until(u),
                    (None, None) => return Err("give hours or until".into()),
                };
                if hours.is_nan() || hours <= 0.0 {
                    return Err("hours must be more than 0".into());
                }
                world.write_message(WaitRequest { hours });
                Ok(json!({ "waiting_hours": hours.min(MAX_SKIP_H) }))
            },
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calendar_reads_days_hours_and_the_year() {
        let c = GameClock::at(2, 12.5);
        assert_eq!(c.day(), 2);
        assert!((c.hour() - 12.5).abs() < 1e-9);
        assert!((c.days() - 2.520_833).abs() < 1e-5);
        assert!((c.day_of_year() - 82.520_833).abs() < 1e-5);
        assert_eq!(c.year(), 0);
        assert_eq!(GameClock::at(300, 0.0).year(), 1);
        assert_eq!(GameClock::at(9, 1.0).weekday(7), 2);
    }

    #[test]
    fn hours_wrap_past_midnight() {
        assert!(hour_in(23.0, 22.0, 6.0));
        assert!(hour_in(3.0, 22.0, 6.0));
        assert!(!hour_in(12.0, 22.0, 6.0));
        assert!(hour_in(8.0, 8.0, 17.0));
        assert!(!hour_in(17.0, 8.0, 17.0));
        assert!(hour_in(4.0, 5.0, 5.0));
        let c = GameClock::at(0, 22.0);
        assert!((c.hours_until(6.0) - 8.0).abs() < 1e-9);
        assert!(c.hours_until(22.0).abs() < 1e-9);
    }
}
