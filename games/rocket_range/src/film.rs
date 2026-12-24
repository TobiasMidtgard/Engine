//! `--film <dir>`: the heavy rocket flies itself to orbit while the camera takes pictures of
//! each moment that matters (the pad, liftoff, the climb, staging, high over Earth, orbit,
//! the map), then the app quits. Time runs in fixed steps so the flight is the same on any
//! machine, rendered or not.
//!
//! `--film-moon <dir>`: the same rocket launched in the day's window to the Moon, flown there
//! and home by [`MoonMission`], with pictures of each burn, the coast out and back (Earth and
//! then the Moon behind the ship), the map, and lunar orbit.
//!
//! `--film-trip <dir>`: Curiosity from the Cape to Gale crater: the Atlas V 541 on
//! 26 November 2011, the parking orbit, the Centaur's burn out to Mars, the spacecraft let go,
//! the cruise and its corrections, the approach, then the landing's pictures.
//!
//! `--film-landing <dir>`: the reusable launcher, built from the vehicle creator's parts. The
//! camera goes with the booster from the moment it lets go (flip, boostback, entry burn, the
//! glide on its grid fins, the hoverslam onto the landing pad), then back to the upper stage
//! for the orbit and the satellites' release.
//!
//! `--film-starship <dir>`: Starship's Flight 5. Super Heavy on its mount beside the tower,
//! the climb on 33 engines, hot staging, the booster's boostback and its landing burn into
//! the tower's arms, then the ship's coast, its belly-first entry, the belly flop, the flip
//! and the landing burn onto the sea. It launches at eight in the morning, the Sun 12° up
//! over the pad, so the ship's return, three quarters of the way round the world, is in the
//! morning sun there too (Flight 5 launched at 7:25 and came down in the dark).

use engine::core::time::TimeSource;
use engine::prelude::*;
use engine::render::RenderPaused;
use engine_space::SpaceClock;
use engine_vehicles::rocket::{
    AscentGuidance, AscentPhase, BellyflopGuidance, BellyflopPhase, LandingGuidance, LandingPhase,
    Rocket,
};
use rocket_range::crew_return::{CrewReturn, ReturnPhase};
use rocket_range::juno::{JunoAfterOrbit, JunoPhase, JunoTrip};
use rocket_range::mars::MarsLanding;
use rocket_range::mars_trip::{
    MarsAfterOrbit, MarsTrip, TripPhase, TripPlanets, atlas_ascent, msl_launch, ready_launcher,
};
use rocket_range::mission::{MoonAfterOrbit, MoonMission, MoonPhase, TripBodies, moon_window};
use rocket_range::rendezvous::{CrewMission, CrewPhase};
use rocket_range::starship::StarshipFlight;
use rocket_range::webb::{WebbAfterOrbit, WebbPhase, WebbTrip};
use rocket_range::{PAD_LAT_DEG, PAD_LON_DEG};

use crate::camera::{RangeCamera, ViewState};

#[derive(Resource, Debug, Clone)]
pub struct Film {
    pub dir: String,
    shot: usize,
    /// Frames since the start, and since the shot's moment came.
    frames: u64,
    waited: u32,
    launched: bool,
    /// Seconds flown since orbit insertion (the guidance's clock stops there).
    in_orbit_s: f64,
    /// Filming the Moon trip: set once the clock is in the launch window.
    moon: bool,
    windowed: bool,
    /// Filming the reusable launcher and its booster's landing.
    landing: bool,
    /// Seconds since the satellites were let go.
    sats_s: Option<f64>,
    /// Filming the crew ship's flight to the station.
    dock: bool,
    /// Filming its return.
    home: bool,
    /// Filming the Mars landing.
    mars: bool,
    /// Filming Curiosity's whole trip, the Cape to Gale crater.
    trip: bool,
    /// Filming Starship's Flight 5.
    starship: bool,
    /// Filming Webb's trip, the pad to L2.
    webb: bool,
    /// Frames since the Atlas was set on the pad.
    on_pad: u64,
    /// Filming Juno's trip, the Cape to Jupiter orbit.
    juno: bool,
    /// Filming Apollo 11's landing at Tranquility Base and the flight back to Columbia.
    apollo: bool,
    /// Filming STS-133: Discovery's climb to orbit and her landing day.
    shuttle: bool,
    artemis: bool,
}

/// One picture: when it is taken and where the camera stands.
struct Shot {
    name: &'static str,
    /// Taken once this holds.
    when: fn(&AscentGuidance, &Film) -> bool,
    view: fn(&mut RangeCamera, &mut ViewState),
}

fn elapsed(s: f64) -> fn(&AscentGuidance, &Film) -> bool {
    // A closure can't be a `fn` pointer when it captures, so the times are spelled out.
    match s as u32 {
        6 => |g, _| g.elapsed_s >= 6.0,
        40 => |g, _| g.elapsed_s >= 40.0,
        85 => |g, _| g.elapsed_s >= 85.0,
        300 => |g, _| g.elapsed_s >= 300.0,
        _ => |g, _| g.elapsed_s >= 500.0,
    }
}

fn shot_list() -> Vec<Shot> {
    vec![
        Shot {
            name: "01_pad",
            when: |_, f| f.frames >= 90,
            view: |c, v| {
                v.fixed_at = Some(DVec3::new(-70.0, 18.0, 150.0));
                c.distance = 160.0;
            },
        },
        Shot {
            name: "02_liftoff",
            when: elapsed(6.0),
            view: |_, v| v.fixed_at = Some(DVec3::new(-70.0, 18.0, 150.0)),
        },
        Shot {
            name: "03_climb",
            when: elapsed(40.0),
            view: |c, v| {
                v.fixed_at = None;
                c.distance = 260.0;
                c.pitch = -0.25;
                c.yaw = 2.2;
            },
        },
        Shot {
            name: "04_max_q",
            when: elapsed(85.0),
            view: |c, _| {
                c.distance = 320.0;
                c.pitch = 0.05;
                c.yaw = 1.2;
            },
        },
        Shot {
            name: "05_staging",
            when: |g, _| {
                g.event("stage 3")
                    .is_some_and(|e| g.elapsed_s > e.sample.t + 1.5)
            },
            view: |c, _| {
                c.distance = 220.0;
                c.pitch = 0.3;
                c.yaw = 2.8;
            },
        },
        Shot {
            name: "06_high_over_earth",
            when: elapsed(300.0),
            view: |c, _| {
                c.distance = 120.0;
                c.pitch = 0.55;
                c.yaw = 3.6;
            },
        },
        Shot {
            name: "07_orbit",
            when: |_, f| f.in_orbit_s > 10.0,
            view: |c, _| {
                c.distance = 70.0;
                c.pitch = 0.15;
                c.yaw = 0.4;
            },
        },
        Shot {
            name: "08_map",
            when: |_, f| f.in_orbit_s > 20.0,
            view: |c, v| {
                v.map = true;
                c.map_distance_radii = 3.2;
                c.yaw = 0.3;
                c.pitch = 0.6;
            },
        },
    ]
}

/// Seconds of flight a frame between pictures, and while one is taken. No more than 2 s: the
/// simulation focus is placed once a frame, and with 4 s frames the ship flew 28 km from where
/// its focus was set and physics stopped stepping it for the frame's last 24 steps, while its
/// engines still burned (it reached orbit 1.8 m/s short, 190 x 184 km).
const FLY_S: f64 = 2.0;
const SETTLE_S: f64 = 0.05;
/// Frames drawn before each picture of the Moon trip, whose other frames are not drawn.
const MOON_SETTLE_FRAMES: u32 = 12;

impl Film {
    pub fn from_args() -> Option<Film> {
        let args: Vec<String> = std::env::args().collect();
        let moon = args.iter().any(|a| a == "--film-moon");
        let landing = args.iter().any(|a| a == "--film-landing");
        let dock = args.iter().any(|a| a == "--film-dock");
        let home = args.iter().any(|a| a == "--film-return");
        let mars = args.iter().any(|a| a == "--film-mars");
        let trip = args.iter().any(|a| a == "--film-trip");
        let juno = args.iter().any(|a| a == "--film-juno");
        let starship = args.iter().any(|a| a == "--film-starship");
        let webb = args.iter().any(|a| a == "--film-webb");
        let apollo = args.iter().any(|a| a == "--film-apollo");
        let shuttle = args.iter().any(|a| a == "--film-shuttle");
        let artemis = args.iter().any(|a| a == "--film-artemis");
        let i = args.iter().position(|a| {
            a == "--film"
                || a == "--film-moon"
                || a == "--film-landing"
                || a == "--film-dock"
                || a == "--film-return"
                || a == "--film-mars"
                || a == "--film-trip"
                || a == "--film-juno"
                || a == "--film-starship"
                || a == "--film-webb"
                || a == "--film-apollo"
                || a == "--film-shuttle"
                || a == "--film-artemis"
        })?;
        Some(Film {
            home,
            mars,
            trip,
            juno,
            starship,
            webb,
            apollo,
            shuttle,
            artemis,
            on_pad: 0,
            moon,
            landing,
            dock,
            sats_s: None,
            windowed: false,
            dir: args
                .get(i + 1)
                .cloned()
                .unwrap_or_else(|| "screenshots/rocket_range".into()),
            // `--film-from N`: start at the Nth shot (the Shuttle's landing day is shot 10).
            shot: args
                .iter()
                .position(|a| a == "--film-from")
                .and_then(|j| args.get(j + 1))
                .and_then(|n| n.parse().ok())
                .unwrap_or(0),
            frames: 0,
            waited: 0,
            launched: false,
            in_orbit_s: 0.0,
        })
    }

    pub fn install(self, app: &mut App) {
        let _ = std::fs::create_dir_all(&self.dir);
        // Two seconds of flight a frame between pictures (120 physics steps; a software
        // renderer takes seconds a frame at 1440p), a twentieth around each picture while
        // the view settles, and the pad's picture before the engines light.
        let mut time = app.world.resource_mut::<Time>();
        time.set_source(TimeSource::Manual {
            step_secs: SETTLE_S,
        });
        time.set_max_delta(FLY_S + 0.5);
        app.world.resource_mut::<FixedTime>().set_max_steps(300);
        if self.artemis {
            app.insert_resource(self)
                .add_systems(Update, run_artemis.after(rocket_range::mission::warp));
        } else if self.shuttle {
            app.insert_resource(self).add_systems(Update, run_shuttle);
        } else if self.apollo {
            app.insert_resource(self)
                .add_systems(Update, run_apollo.after(rocket_range::apollo::warp_up));
        } else if self.webb {
            app.world.resource_mut::<crate::Range>().pick = crate::WEBB_PICK;
            app.insert_resource(self)
                .add_systems(Update, run_webb.after(rocket_range::webb::warp_webb));
        } else if self.starship {
            app.world.resource_mut::<crate::Range>().pick = crate::STARSHIP_PICK;
            app.insert_resource(self).add_systems(Update, run_starship);
        } else if self.juno {
            app.world.resource_mut::<crate::Range>().pick = crate::JUNO_PICK;
            app.insert_resource(self)
                .add_systems(Update, run_juno.after(rocket_range::juno::warp_juno));
        } else if self.trip {
            app.world.resource_mut::<crate::Range>().pick = crate::ATLAS_PICK;
            app.insert_resource(self)
                .add_systems(Update, run_trip.after(rocket_range::mars_trip::warp_trip));
        } else if self.mars {
            app.insert_resource(self).add_systems(Update, run_mars);
        } else if self.moon {
            app.insert_resource(self)
                .add_systems(Update, run_moon.after(rocket_range::mission::warp));
        } else if self.home {
            app.insert_resource(self).add_systems(
                Update,
                run_return.after(rocket_range::crew_return::return_warp),
            );
        } else if self.dock {
            // The crew launcher is the fifth rocket on the range's list.
            app.world.resource_mut::<crate::Range>().pick = 4;
            app.insert_resource(self)
                .add_systems(Update, run_dock.after(rocket_range::rendezvous::warp));
        } else if self.landing {
            // The reusable launcher is the second rocket on the range's list.
            app.world.resource_mut::<crate::Range>().pick = 1;
            app.insert_resource(self).add_systems(Update, run_landing);
        } else {
            app.insert_resource(self).add_systems(Update, run);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    mut film: ResMut<Film>,
    range: Res<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    guidance: Query<&AscentGuidance>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
) {
    film.frames += 1;
    let Some(ship) = range.ship else {
        return;
    };
    let list = shot_list();
    if film.shot >= 1 && !film.launched {
        film.launched = true;
        commands.entity(ship).insert(AscentGuidance {
            handover_gamma_deg: 19.1,
            max_accel_g: 4.0,
            ..AscentGuidance::circular(range.target_m, range.azimuth_deg)
        });
    }
    let g = guidance.get(ship).cloned().unwrap_or_default();
    if g.phase == AscentPhase::Failed || film.frames > 20_000 {
        exit.write(AppExit::Success);
        return;
    }
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    if g.phase == AscentPhase::Orbit {
        film.in_orbit_s += time.delta_secs_f64();
    }
    let due = (shot.when)(&g, &film);
    let step = if due || !film.launched {
        SETTLE_S
    } else {
        FLY_S
    };
    time.set_source(TimeSource::Manual { step_secs: step });
    if !due {
        return;
    }
    if film.waited == 0 {
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
    }
    film.waited += 1;
    // A few frames for the view (and the ground under it) to settle.
    if film.waited == 4 {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= 6 {
        film.waited = 0;
        film.shot += 1;
    }
}

/// One picture of the Moon trip.
struct MoonShot {
    name: &'static str,
    when: fn(&MoonMission, f64) -> bool,
    view: fn(&mut RangeCamera, &mut ViewState),
}

/// When the burn called `name` ended (space clock).
fn cut(m: &MoonMission, name: &str) -> Option<f64> {
    m.burns.iter().find(|b| b.name == name).map(|b| b.cutoff)
}

fn burning_for(m: &MoonMission, name: &str, t: f64, s: f64) -> bool {
    m.burning()
        .is_some_and(|(n, lit)| n == name && t - lit >= s)
}

fn chase(c: &mut RangeCamera, v: &mut ViewState, distance: f64, yaw: f64, pitch: f64) {
    v.map = false;
    v.fixed_at = None;
    v.backdrop = None;
    v.backdrop_ship = None;
    v.fill_lm = None;
    v.in_ship = None;
    v.aim_up_m = 0.0;
    v.pair = None;
    c.distance = distance;
    c.yaw = yaw;
    c.pitch = pitch;
}

fn behind(c: &mut RangeCamera, v: &mut ViewState, body: &str, distance: f64, yaw: f64, pitch: f64) {
    chase(c, v, distance, yaw, pitch);
    v.backdrop = Some(body.into());
}

/// On the Sun's side of the ship, the Sun behind the camera: `turn` from straight down the
/// sunlight (radians round it), raised by `pitch`.
fn sunlit(c: &mut RangeCamera, v: &mut ViewState, distance: f64, turn: f64, pitch: f64) {
    behind(c, v, "Sun", distance, std::f64::consts::PI - turn, pitch);
}

/// On the cold side of Webb's sunshield, the Sun behind it, `turn` round from straight down
/// the sunlight: the telescope is in the shade there, so a fill lamp beside the camera lights
/// it as a photographer's would, about a tenth of sunlight at the ship.
fn cold(c: &mut RangeCamera, v: &mut ViewState, distance: f64, turn: f64, pitch: f64) {
    behind(c, v, "Sun", distance, turn, pitch);
    let lux = 12_000.0;
    v.fill_lm = Some((lux * 4.0 * std::f64::consts::PI * distance * distance) as f32);
}

/// Framed on Webb in its own axes (+Y away from the Sun through the sunshield to the
/// telescope, +Z the way the telescope looks): the camera off along `dir`, aimed `aim_up` m up
/// the tower, and the fill lamp beside it (the telescope's side is in the sunshield's shade).
fn webb_at(c: &mut RangeCamera, v: &mut ViewState, distance: f64, dir: DVec3, aim_up: f64) {
    chase(c, v, distance, 0.0, 0.0);
    v.in_ship = Some(dir);
    v.aim_up_m = aim_up;
    let lux = 12_000.0;
    v.fill_lm = Some((lux * 4.0 * std::f64::consts::PI * distance * distance) as f32);
}

fn moon_shots() -> Vec<MoonShot> {
    vec![
        MoonShot {
            name: "21_tli_burn",
            when: |m, t| burning_for(m, "TLI", t, 120.0),
            view: |c, v| chase(c, v, 150.0, 2.6, 0.22),
        },
        MoonShot {
            name: "22_leaving_earth",
            when: |m, t| cut(m, "TLI").is_some_and(|c| t > c + 3.0 * 3600.0),
            view: |c, v| behind(c, v, "Earth", 45.0, 0.25, 0.12),
        },
        MoonShot {
            name: "23_map_out",
            when: |m, t| cut(m, "TLI").is_some_and(|c| t > c + 20.0 * 3600.0),
            view: |c, v| {
                chase(c, v, 45.0, 0.3, 1.1);
                v.map = true;
                c.map_distance_radii = 90.0;
            },
        },
        MoonShot {
            name: "24_moon_ahead",
            when: |m, t| {
                m.phase == MoonPhase::ToMoon
                    && m.planned_pass.is_some_and(|p| t > p.t - 2.5 * 3600.0)
            },
            view: |c, v| behind(c, v, "Moon", 40.0, 0.2, 0.08),
        },
        MoonShot {
            name: "25_loi_burn",
            when: |m, t| burning_for(m, "LOI-1", t, 120.0),
            view: |c, v| chase(c, v, 40.0, 2.4, 0.2),
        },
        MoonShot {
            name: "26_over_the_moon",
            when: |m, t| cut(m, "LOI-2").is_some_and(|c| t > c + 1_800.0),
            view: |c, v| chase(c, v, 35.0, 1.2, 0.5),
        },
        MoonShot {
            name: "27_earth_over_the_moon",
            when: |m, t| cut(m, "LOI-2").is_some_and(|c| t > c + 1_900.0),
            view: |c, v| behind(c, v, "Earth", 35.0, 0.15, 0.05),
        },
        MoonShot {
            name: "28_map_moon",
            when: |m, t| cut(m, "LOI-2").is_some_and(|c| t > c + 2_000.0),
            view: |c, v| {
                chase(c, v, 35.0, 0.3, 1.0);
                v.map = true;
                c.map_distance_radii = 5.0;
            },
        },
        MoonShot {
            name: "29_tei_burn",
            when: |m, t| burning_for(m, "TEI", t, 100.0),
            view: |c, v| chase(c, v, 40.0, 2.2, 0.25),
        },
        MoonShot {
            name: "30_moon_behind",
            when: |m, t| cut(m, "TEI").is_some_and(|c| t > c + 4.0 * 3600.0),
            view: |c, v| behind(c, v, "Moon", 40.0, 0.25, 0.1),
        },
        MoonShot {
            name: "31_map_home",
            when: |m, t| cut(m, "TEI").is_some_and(|c| t > c + 12.0 * 3600.0),
            view: |c, v| {
                chase(c, v, 40.0, 0.3, 1.1);
                v.map = true;
                c.map_distance_radii = 90.0;
            },
        },
        MoonShot {
            name: "32_earth_ahead",
            when: |m, t| {
                m.phase == MoonPhase::Home
                    && m.next_event()
                        .is_some_and(|(w, at)| w == "entry interface" && t > at + 240.0)
            },
            view: |c, v| behind(c, v, "Earth", 35.0, 0.2, 0.06),
        },
        MoonShot {
            name: "33_entry_interface",
            when: |m, _| m.phase == MoonPhase::Entry,
            view: |c, v| chase(c, v, 40.0, 2.0, 0.15),
        },
        MoonShot {
            name: "34_entry_fireball",
            when: |m, _| m.phase == MoonPhase::Entry && m.entry_now.is_some_and(|s| s.g > 5.0),
            view: |c, v| chase(c, v, 45.0, 2.4, 0.12),
        },
        MoonShot {
            name: "35_entry_second_dip",
            when: |m, _| {
                m.phase == MoonPhase::Entry
                    && m.entry_now
                        .is_some_and(|s| s.speed_mps < 4_500.0 && s.g > 3.0)
            },
            view: |c, v| chase(c, v, 40.0, 0.6, 0.25),
        },
        MoonShot {
            name: "36_drogues",
            when: |m, _| {
                m.chutes_open
                    && m.entry_now
                        .is_some_and(|s| (3_500.0..6_500.0).contains(&s.altitude_m))
            },
            view: |c, v| chase(c, v, 40.0, 2.0, -0.1),
        },
        MoonShot {
            name: "37_main_parachutes",
            when: |m, _| m.chutes_open && m.entry_now.is_some_and(|s| s.altitude_m < 2_000.0),
            view: |c, v| chase(c, v, 95.0, 2.2, -0.12),
        },
        MoonShot {
            name: "38_splashdown",
            // A second after, the mains let go and the beacon on.
            when: |m, t| {
                m.phase == MoonPhase::Arrived
                    && m.entry
                        .zip(m.landing)
                        .is_some_and(|(e, l)| t > e.t + l.t + 1.0)
            },
            view: |c, v| chase(c, v, 45.0, 1.0, 0.18),
        },
    ]
}

/// The Moon trip's film: into the window, up to orbit, then the trip's pictures.
#[allow(clippy::too_many_arguments)]
fn run_moon(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    missions: Query<&MoonMission>,
    guidance: Query<&AscentGuidance>,
    all: Query<Entity, With<engine_vehicles::rocket::Rocket>>,
    trip: Option<Res<TripBodies>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
) {
    film.frames += 1;
    if film.frames > 1_000_000 {
        exit.write(AppExit::Success);
        return;
    }
    // Into the window, with a fresh rocket on the pad, and away.
    if !film.windowed {
        let Some(at) = trip.as_deref().and_then(|b| {
            moon_window(
                b,
                PAD_LAT_DEG,
                PAD_LON_DEG,
                range.azimuth_deg as f64,
                clock.seconds + 600.0,
            )
        }) else {
            return;
        };
        for e in &all {
            commands.entity(e).despawn();
        }
        clock.seconds = at;
        clock.warp = 1.0;
        commands.queue(|world: &mut World| {
            engine_space::travel_home(world, 0.0);
        });
        let ship = crate::spawn_ship(&mut commands, &range);
        commands.entity(ship).insert((
            AscentGuidance {
                handover_gamma_deg: 19.1,
                max_accel_g: 4.0,
                ..AscentGuidance::circular(range.target_m, range.azimuth_deg)
            },
            MoonAfterOrbit::default(),
        ));
        range.ship = Some(ship);
        film.windowed = true;
        return;
    }
    let Some(ship) = range.ship else {
        return;
    };
    if guidance
        .get(ship)
        .is_ok_and(|g| g.phase == AscentPhase::Failed)
    {
        exit.write(AppExit::Success);
        return;
    }
    let list = moon_shots();
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    let due = missions
        .get(ship)
        .is_ok_and(|m| (shot.when)(m, clock.seconds) || m.phase == MoonPhase::Failed);
    if missions
        .get(ship)
        .is_ok_and(|m| m.phase == MoonPhase::Failed)
    {
        engine::core::log::warn!("film: the trip failed");
        exit.write(AppExit::Success);
        return;
    }
    // Six days of flight, a quarter of a million frames: only the frames round each picture
    // are drawn (a software renderer takes seconds for each at 1440p), and the others are a
    // physics step each, as in the game. The trip reads the ship once a frame, and with 2 s
    // frames the translunar injection steered on a state 2 s old: 72 m/s over, and no
    // correction could bring it back to the Moon.
    time.set_source(TimeSource::Manual {
        step_secs: if due { SETTLE_S } else { 1.0 / 60.0 },
    });
    if !due {
        commands.insert_resource(RenderPaused);
        return;
    }
    commands.remove_resource::<RenderPaused>();
    // Hold the clock still enough for the picture (the trip's warp would race on).
    clock.warp = 1.0;
    if film.waited == 0 {
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
    }
    film.waited += 1;
    // A dozen drawn frames first, for the exposure and the temporal filters to settle.
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.map = false;
        view.backdrop = None;
    }
}

/// The landing film starts once the Sun is this high over the pad (the sine of 36°: it gets
/// that high at the Cape on any day of the year).
const FILM_SUN_SIN: f64 = 0.588;

/// What a picture of the reusable launcher's flight can go by.
struct Seen<'a> {
    ascent: &'a AscentGuidance,
    landing: Option<&'a LandingGuidance>,
    frames: u64,
    in_orbit_s: f64,
    sats_s: f64,
}

impl Seen<'_> {
    /// Seconds since the ascent's event `what`.
    fn since(&self, what: &str) -> Option<f64> {
        self.ascent
            .event(what)
            .map(|e| self.ascent.elapsed_s - e.sample.t)
    }

    /// Seconds since the booster's event `what`.
    fn home_since(&self, what: &str) -> Option<f64> {
        let l = self.landing?;
        l.event(what).map(|e| l.elapsed_s - e.sample.t)
    }

    /// The booster's last sample, once it is in `phase`.
    fn home(&self, phase: LandingPhase) -> Option<&engine_vehicles::rocket::LandingSample> {
        self.landing
            .filter(|l| l.phase == phase)
            .and_then(|l| l.track.last())
    }
}

/// One picture of the reusable launcher's flight: of the ship or of its booster.
struct LandingShot {
    name: &'static str,
    booster: bool,
    when: fn(&Seen) -> bool,
    view: fn(&mut RangeCamera, &mut ViewState),
}

/// A camera standing on the ground by the landing pad, `offset` from its middle.
fn by_the_pad(v: &mut ViewState, offset: DVec3) {
    v.map = false;
    v.backdrop = None;
    v.fixed_at = Some(rocket_range::recovery::LANDING_PAD_OFFSET + offset);
}

fn landing_shots() -> Vec<LandingShot> {
    let ship = |name, when, view| LandingShot {
        name,
        booster: false,
        when,
        view,
    };
    let booster = |name, when, view| LandingShot {
        name,
        booster: true,
        when,
        view,
    };
    vec![
        ship(
            "51_on_the_pad",
            |s| s.frames >= 40,
            |c, v| {
                v.fixed_at = Some(DVec3::new(-80.0, 30.0, 165.0));
                c.distance = 160.0;
            },
        ),
        ship(
            "52_liftoff",
            |s| s.ascent.elapsed_s >= 7.0,
            |_, v| v.fixed_at = Some(DVec3::new(-80.0, 30.0, 165.0)),
        ),
        ship(
            "53_climb",
            |s| s.ascent.elapsed_s >= 45.0,
            |c, v| chase(c, v, 230.0, 2.2, -0.25),
        ),
        ship(
            "54_stage_separation",
            |s| s.since("stage 2").is_some_and(|t| t > 4.0),
            |c, v| chase(c, v, 170.0, 2.9, 0.3),
        ),
        ship(
            "55_fairing_off",
            |s| s.since("stage 3").is_some_and(|t| t > 2.2),
            |c, v| chase(c, v, 62.0, 2.5, 0.32),
        ),
        booster(
            "56_boostback_burn",
            |s| s.home_since("boostback start").is_some_and(|t| t > 9.0),
            |c, v| chase(c, v, 150.0, 1.0, 0.25),
        ),
        booster(
            "57_over_the_top",
            |s| s.home(LandingPhase::Coast).is_some_and(|x| x.climb < 0.0),
            |c, v| chase(c, v, 105.0, 2.4, 0.6),
        ),
        booster(
            "58_entry_burn",
            |s| s.home_since("entry burn start").is_some_and(|t| t > 5.0),
            |c, v| chase(c, v, 150.0, 0.8, 0.4),
        ),
        booster(
            "59_grid_fin_glide",
            |s| {
                s.home(LandingPhase::Glide)
                    .is_some_and(|x| x.altitude_m < 14_000.0)
            },
            |c, v| chase(c, v, 85.0, 2.2, 0.75),
        ),
        booster(
            "60_landing_burn",
            |s| {
                s.home(LandingPhase::LandingBurn)
                    .is_some_and(|x| x.height_m < 1_500.0)
            },
            |c, v| chase(c, v, 130.0, 1.1, 0.12),
        ),
        booster(
            "61_legs_down",
            |s| {
                s.home(LandingPhase::LandingBurn)
                    .is_some_and(|x| x.height_m < 130.0)
            },
            |_, v| by_the_pad(v, DVec3::new(75.0, 9.0, 120.0)),
        ),
        booster(
            "62_touchdown",
            |s| {
                s.home(LandingPhase::LandingBurn)
                    .is_some_and(|x| x.height_m < 12.0)
                    || s.home(LandingPhase::Landed).is_some()
            },
            |_, v| by_the_pad(v, DVec3::new(75.0, 9.0, 120.0)),
        ),
        booster(
            "63_standing_on_the_pad",
            |s| s.home_since("touchdown").is_some_and(|t| t > 6.0),
            |c, v| chase(c, v, 80.0, 0.9, 0.1),
        ),
        // The launch pad and its tower behind the landed booster.
        booster(
            "64_home_again",
            |s| s.home_since("touchdown").is_some_and(|t| t > 8.0),
            |_, v| by_the_pad(v, DVec3::new(-138.0, 26.0, 59.0)),
        ),
        ship(
            "65_orbit",
            |s| s.in_orbit_s > 8.0,
            |c, v| chase(c, v, 70.0, 0.4, 0.15),
        ),
        ship(
            "66_satellites_away",
            |s| s.sats_s > 25.0,
            |c, v| chase(c, v, 75.0, 1.9, 0.3),
        ),
        ship(
            "67_satellite_train",
            |s| s.sats_s > 100.0,
            |c, v| chase(c, v, 190.0, 1.6, 0.2),
        ),
        ship(
            "68_map",
            |s| s.sats_s > 104.0,
            |c, v| {
                chase(c, v, 70.0, 0.3, 0.6);
                v.map = true;
                c.map_distance_radii = 3.2;
            },
        ),
    ]
}

/// The reusable launcher's film: up, the booster home, the upper stage's orbit and its
/// satellites.
#[allow(clippy::too_many_arguments)]
fn run_landing(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    guidance: Query<&AscentGuidance>,
    boosters: Query<(Entity, &LandingGuidance)>,
    mut rockets: Query<&mut Rocket>,
    all: Query<Entity, With<Rocket>>,
    space: Option<Res<engine_space::SpaceState>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
) {
    film.frames += 1;
    // A daytime launch: the clock is run on until the Sun stands well up over the pad, and a
    // fresh rocket is stood there.
    if !film.windowed {
        let sun_up = space
            .as_deref()
            .and_then(|s| s.body("Sun"))
            .map(|b| b.world_position.normalize_or(DVec3::NEG_Y).y);
        match sun_up {
            Some(up) if up < FILM_SUN_SIN && film.frames < 400 => {
                clock.seconds += 300.0;
                commands.insert_resource(RenderPaused);
            }
            Some(_) => {
                for e in &all {
                    commands.entity(e).despawn();
                }
                clock.warp = 1.0;
                let stand = range.stand_m();
                commands.queue(move |world: &mut World| {
                    engine_space::travel_home(world, stand);
                });
                range.ship = Some(crate::spawn_ship(&mut commands, &range));
                film.windowed = true;
                film.frames = 0;
            }
            None => {}
        }
        return;
    }
    let Some(ship) = range.ship else {
        return;
    };
    let list = landing_shots();
    if film.shot >= 1 && !film.launched {
        film.launched = true;
        commands.entity(ship).insert(range.guidance());
    }
    let g = guidance.get(ship).cloned().unwrap_or_default();
    let home = boosters.iter().next();
    let failed = g.phase == AscentPhase::Failed
        || home.is_some_and(|(_, l)| l.phase == LandingPhase::Failed);
    let Some(shot) = list.get(film.shot).filter(|_| film.frames < 400_000) else {
        exit.write(AppExit::Success);
        return;
    };
    let dt = time.delta_secs_f64();
    if g.phase == AscentPhase::Orbit {
        film.in_orbit_s += dt;
        // In orbit: let the satellites go.
        if film.in_orbit_s > 12.0
            && film.sats_s.is_none()
            && let Ok(mut rocket) = rockets.get_mut(ship)
        {
            rocket.stage();
            film.sats_s = Some(0.0);
        }
    }
    if let Some(t) = &mut film.sats_s {
        *t += dt;
    }
    let seen = Seen {
        ascent: &g,
        landing: home.map(|(_, l)| l),
        frames: film.frames,
        in_orbit_s: film.in_orbit_s,
        sats_s: film.sats_s.unwrap_or(0.0),
    };
    // A failed flight still gets its pictures, so that what went wrong can be seen.
    let due = (shot.when)(&seen) || failed;
    // One physics step a frame, as in the game; only the frames round a picture are drawn.
    time.set_source(TimeSource::Manual {
        step_secs: 1.0 / 60.0,
    });
    if !due && film.launched {
        commands.insert_resource(RenderPaused);
        return;
    }
    commands.remove_resource::<RenderPaused>();
    if !due {
        return;
    }
    if film.waited == 0 {
        range.watch = if shot.booster {
            home.map(|(e, _)| e)
        } else {
            None
        };
        view.map = false;
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        if failed {
            film.shot = list.len();
        }
    }
}

/// What a picture of the crew flight goes by.
struct DockSeen<'a> {
    m: Option<&'a CrewMission>,
    ascent_s: f64,
    /// Since liftoff, s.
    since: f64,
}

impl DockSeen<'_> {
    fn burning_for(&self, name: &str, s: f64) -> bool {
        self.m.is_some_and(|m| {
            m.burning() == Some(name)
                && m.burns.last().is_some_and(|b| {
                    b.name == name && self.since + m.launch_t.unwrap_or(0.0) - b.ignite >= s
                })
        })
    }

    fn range(&self) -> Option<f64> {
        self.m
            .filter(|m| m.phase == CrewPhase::Approach)
            .and_then(|m| m.approach.last())
            .map(|s| s.range_m)
    }

    fn event_since(&self, what: &str) -> Option<f64> {
        let m = self.m?;
        let e = m.approach_events.iter().find(|(w, _)| w == what)?;
        let last = m.approach.last()?;
        Some(last.t - e.1.t)
    }
}

struct DockShot {
    name: &'static str,
    when: fn(&DockSeen) -> bool,
    /// The camera; `true` in the last argument: behind the ship from the station.
    view: fn(&mut RangeCamera, &mut ViewState),
    from_station: bool,
}

fn dock_shots() -> Vec<DockShot> {
    let shot = |name, when, view| DockShot {
        name,
        when,
        view,
        from_station: false,
    };
    let toward = |name, when, view| DockShot {
        name,
        when,
        view,
        from_station: true,
    };
    vec![
        shot(
            "71_crew_on_the_pad",
            |_| true,
            |c, v| chase(c, v, 150.0, 0.7, 0.12),
        ),
        shot(
            "72_crew_liftoff",
            |s| s.ascent_s >= 7.0,
            |c, v| chase(c, v, 130.0, 0.9, 0.08),
        ),
        shot(
            "73_crew_ascent",
            |s| s.ascent_s >= 120.0,
            |c, v| behind(c, v, "Earth", 110.0, 0.5, 0.25),
        ),
        shot(
            "74_crew_ship_away",
            |s| {
                s.m.is_some_and(|m| m.insertion_s > 0.0 && s.since >= m.insertion_s + 7.0)
            },
            |c, v| behind(c, v, "Earth", 45.0, 0.9, 0.3),
        ),
        shot(
            "75_sb1_burn",
            |s| s.burning_for("SB1", 50.0),
            |c, v| behind(c, v, "Earth", 28.0, 2.6, 0.25),
        ),
        shot(
            "76_sb2_burn",
            |s| s.burning_for("SB2", 30.0),
            |c, v| behind(c, v, "Earth", 30.0, -0.6, 0.35),
        ),
        toward(
            "77_approach_3_km",
            |s| s.event_since("braking").is_some_and(|t| t >= 20.0),
            |c, v| chase(c, v, 26.0, 0.12, 0.12),
        ),
        toward(
            "78_holding_200_m",
            |s| s.event_since("holding").is_some_and(|t| t >= 40.0),
            |c, v| chase(c, v, 24.0, 0.15, 0.1),
        ),
        toward(
            "79_final_approach_40_m",
            |s| s.range().is_some_and(|r| r < 40.0),
            |c, v| chase(c, v, 55.0, 1.25, 0.25),
        ),
        toward(
            "80_contact",
            |s| s.range().is_some_and(|r| r < 1.5),
            |c, v| chase(c, v, 22.0, 1.35, 0.2),
        ),
        shot(
            "81_docked",
            |s| {
                s.m.is_some_and(|m| m.phase == CrewPhase::Docked && s.since >= m.docked_s + 8.0)
            },
            |c, v| behind(c, v, "Earth", 150.0, 0.5, 0.35),
        ),
        shot(
            "82_docked_close",
            |s| {
                s.m.is_some_and(|m| m.phase == CrewPhase::Docked && s.since >= m.docked_s + 12.0)
            },
            |c, v| behind(c, v, "Earth", 70.0, 2.3, 0.15),
        ),
    ]
}

/// The crew flight's film: a launch time that puts the Sun on the pad and on the docking,
/// then the flight's pictures (only the frames round each are drawn).
#[allow(clippy::too_many_arguments)]
fn run_dock(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    missions: Query<&CrewMission>,
    guidance: Query<&AscentGuidance>,
    all: Query<Entity, With<engine_vehicles::rocket::Rocket>>,
    space: Option<Res<engine_space::SpaceState>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
) {
    film.frames += 1;
    if film.frames > 2_000_000 {
        exit.write(AppExit::Success);
        return;
    }
    if !film.windowed {
        let Some(at) = space.as_deref().and_then(|s| {
            rocket_range::rendezvous::sunlit_launch(s, clock.seconds, clock.seconds + 60.0)
        }) else {
            return;
        };
        for e in &all {
            commands.entity(e).despawn();
        }
        clock.seconds = at;
        clock.warp = 1.0;
        let stand = range.stand_m();
        commands.queue(move |world: &mut World| {
            engine_space::travel_home(world, stand);
        });
        let ship = crate::spawn_ship(&mut commands, &range);
        range.ship = Some(ship);
        film.windowed = true;
        return;
    }
    let m = missions.iter().next();
    if m.is_some_and(|m| m.phase == CrewPhase::Failed) {
        engine::core::log::warn!("film: the crew flight failed: {:?}", m.map(|m| &m.notes));
        exit.write(AppExit::Success);
        return;
    }
    let ascent_s = range
        .ship
        .and_then(|s| guidance.get(s).ok())
        .map_or(f64::INFINITY, |g| g.elapsed_s);
    let seen = DockSeen {
        m,
        ascent_s,
        since: m
            .and_then(|m| m.launch_t)
            .map_or(0.0, |l| clock.seconds - l),
    };
    let list = dock_shots();
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    let due = (shot.when)(&seen) && (film.launched || film.shot == 0);
    time.set_source(TimeSource::Manual {
        step_secs: if due { SETTLE_S } else { 1.0 / 60.0 },
    });
    if !due {
        commands.insert_resource(RenderPaused);
        return;
    }
    commands.remove_resource::<RenderPaused>();
    clock.warp = 1.0;
    if film.waited == 0 {
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
        view.backdrop_ship = if shot.from_station {
            m.map(|m| m.station)
        } else {
            None
        };
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.backdrop = None;
        view.backdrop_ship = None;
        // After the pad's picture, away.
        if !film.launched
            && let Some(ship) = range.ship
        {
            film.launched = true;
            crate::start_crew_flight(&mut commands, ship);
        }
    }
}

/// What a picture of the return goes by.
struct HomeSeen<'a> {
    m: Option<&'a CrewReturn>,
    /// Space clock.
    t: f64,
}

impl HomeSeen<'_> {
    /// Seconds since the event `what`, if it has come.
    fn since(&self, what: &str) -> Option<f64> {
        let m = self.m?;
        m.event_at(what).map(|e| m.since(self.t) - e)
    }
}

struct HomeShot {
    name: &'static str,
    when: fn(&HomeSeen) -> bool,
    view: fn(&mut RangeCamera, &mut ViewState),
    /// Look at the ship from beyond the station (the station in the picture).
    from_station: bool,
    /// Stand on the ground this far from the capsule (east, up, north), m.
    ground: Option<DVec3>,
}

fn return_shots() -> Vec<HomeShot> {
    let shot = |name, when, view| HomeShot {
        name,
        when,
        view,
        from_station: false,
        ground: None,
    };
    let toward = |name, when, view| HomeShot {
        name,
        when,
        view,
        from_station: true,
        ground: None,
    };
    vec![
        shot(
            "90_docked_before_leaving",
            |s| {
                s.m.is_some_and(|m| m.phase == ReturnPhase::Waiting && s.t >= m.undock_at - 40.0)
            },
            |c, v| behind(c, v, "Earth", 120.0, 0.6, 0.3),
        ),
        toward(
            "91_undocking",
            |s| s.since("undocking").is_some_and(|t| t >= 50.0),
            |c, v| chase(c, v, 22.0, 2.4, 0.18),
        ),
        toward(
            "92_separation_burn",
            |s| s.since("separation burn").is_some_and(|t| t >= 6.0),
            |c, v| chase(c, v, 18.0, 2.6, 0.2),
        ),
        shot(
            "93_deorbit_burn",
            |s| s.since("deorbit burn").is_some_and(|t| t >= 90.0),
            |c, v| behind(c, v, "Earth", 26.0, 2.5, 0.25),
        ),
        shot(
            "94_module_separation",
            |s| s.since("module separation").is_some_and(|t| t >= 5.0),
            |c, v| behind(c, v, "Earth", 24.0, 1.3, 0.3),
        ),
        shot(
            "95_entry_fireball",
            |s| {
                s.m.is_some_and(|m| {
                    m.phase == ReturnPhase::Entry
                        && m.track.last().is_some_and(|t| t.altitude_m < 58_000.0)
                })
            },
            |c, v| chase(c, v, 22.0, 2.2, 0.15),
        ),
        shot(
            "96_drogue",
            |s| s.since("drogue").is_some_and(|t| t >= 5.0),
            |c, v| chase(c, v, 45.0, 0.7, -0.25),
        ),
        shot(
            "97_main_parachute",
            |s| s.since("main parachute").is_some_and(|t| t >= 20.0),
            |c, v| chase(c, v, 95.0, 0.9, -0.15),
        ),
        HomeShot {
            name: "98_soft_landing_motor",
            when: |s| s.since("soft-landing motor").is_some_and(|t| t >= 0.05),
            view: |c, v| chase(c, v, 30.0, 0.0, 0.0),
            from_station: false,
            ground: Some(DVec3::new(-130.0, 2.0, -85.0)),
        },
        HomeShot {
            name: "99_down_by_the_range",
            when: |s| s.since("touchdown").is_some_and(|t| t >= 6.0),
            view: |c, v| chase(c, v, 30.0, 0.0, 0.0),
            from_station: false,
            ground: Some(DVec3::new(-24.0, 2.5, 14.0)),
        },
    ]
}

/// The return's film: the crew ship docked at the station (spawned so), the day's pass found
/// and the days warped by, then the pictures of the way home.
#[allow(clippy::too_many_arguments)]
fn run_return(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    missions: Query<&CrewReturn>,
    docked: Query<Entity, With<engine_vehicles::rocket::docking::Docked>>,
    bodies: Query<&Transform, With<Rocket>>,
    all: Query<Entity, With<Rocket>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
    pending: Option<Res<PendingReturn>>,
    ground: Option<Res<engine::world::Ground>>,
) {
    film.frames += 1;
    if film.frames > 2_000_000 {
        exit.write(AppExit::Success);
        return;
    }
    // The stack is spawned once the world's space is up (tried again until it is).
    if film.windowed
        && pending.is_none()
        && missions.is_empty()
        && docked.is_empty()
        && bodies.is_empty()
        && film.frames.is_multiple_of(30)
    {
        film.windowed = false;
    }
    if !film.windowed {
        // Up to the station: the range's rockets away, the stack spawned in orbit.
        for e in &all {
            commands.entity(e).despawn();
        }
        range.ship = None;
        commands.queue(|world: &mut World| {
            if let Some((station, port)) = rocket_range::crew_return::spawn_docked(world, true) {
                world.insert_resource(PendingReturn(station, port));
            }
        });
        film.windowed = true;
        return;
    }
    let m = missions.iter().next();
    if film.frames.is_multiple_of(50_000) {
        engine::core::log::info!(
            "film: return {:?} at clock {:.0} s, warp {}, next {:.0}, docked {}",
            m.map(|m| m.phase),
            clock.seconds,
            clock.warp,
            m.map_or(0.0, |m| m.next_at),
            docked.iter().count()
        );
    }
    if m.is_none() {
        // Docked yet? Then the return takes over.
        if let Some(station) = docked.iter().next() {
            commands.queue(move |world: &mut World| {
                let Some(p) = world.remove_resource::<PendingReturn>() else {
                    return;
                };
                let now = world.resource::<SpaceClock>().seconds;
                world.spawn(CrewReturn::new(p.0, p.1, now));
            });
            range.ship = Some(station);
        }
        commands.insert_resource(RenderPaused);
        return;
    }
    let m = m.expect("the return");
    if m.phase == ReturnPhase::Failed {
        engine::core::log::warn!("film: the return failed: {:?}", m.notes);
        exit.write(AppExit::Success);
        return;
    }
    // The camera goes with the ship once it is away.
    if let Some(ship) = m.ship
        && bodies.contains(ship)
    {
        range.ship = Some(ship);
    }
    let seen = HomeSeen {
        m: Some(m),
        t: clock.seconds,
    };
    let list = return_shots();
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    let due = (shot.when)(&seen);
    time.set_source(TimeSource::Manual {
        step_secs: if due { SETTLE_S } else { 1.0 / 60.0 },
    });
    if !due {
        commands.insert_resource(RenderPaused);
        return;
    }
    commands.remove_resource::<RenderPaused>();
    clock.warp = 1.0;
    if film.waited == 0 {
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
        view.backdrop_ship = if shot.from_station {
            Some(m.station)
        } else {
            None
        };
        if let (Some(off), Some(tf)) = (shot.ground, range.ship.and_then(|s| bodies.get(s).ok())) {
            // Standing on the ground there (the ground under the capsule where it has none).
            let mut at = DVec3::new(
                tf.translation.x + off.x,
                tf.translation.y - m.height_m.min(50.0),
                tf.translation.z + off.z,
            );
            if let Some(g) = ground.as_deref().and_then(|g| g.0.height(at)) {
                at.y = g;
            }
            at.y += off.y;
            view.fixed_at = Some(at);
        }
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.backdrop = None;
        view.backdrop_ship = None;
        view.fixed_at = None;
    }
}

/// The station and its port, between spawning the docked stack and the return taking over.
#[derive(Resource)]
struct PendingReturn(Entity, usize);

// ---------------------------------------------------------------- Mars

/// One picture of the Mars landing: when, where the camera stands, and what it follows.
struct MarsShot {
    name: &'static str,
    when: fn(&MarsLanding) -> bool,
    view: fn(&mut RangeCamera, &mut ViewState),
    /// Follow the rover instead of the descent stage.
    rover: bool,
    /// Stand on the ground this far from it (east, up, north), m.
    ground: Option<DVec3>,
}

fn mars_shots() -> Vec<MarsShot> {
    let shot = |name, when, view| MarsShot {
        name,
        when,
        view,
        rover: false,
        ground: None,
    };
    vec![
        shot(
            "m01_entry_interface",
            // Long enough after arriving for Mars's ground to have streamed in below.
            |m| m.t > 30.0,
            |c, v| behind(c, v, "Mars", 16.0, 2.5, 0.35),
        ),
        shot(
            "m02_entry_plasma",
            |m| m.log.last().is_some_and(|s| s.g > 9.0),
            |c, v| chase(c, v, 18.0, 2.2, 0.12),
        ),
        shot(
            "m03_guided_flight",
            |m| m.log.last().is_some_and(|s| s.speed_mps < 2_200.0),
            |c, v| chase(c, v, 24.0, 0.6, 0.16),
        ),
        shot(
            "m04_balance_masses",
            |m| m.since("balance masses away").is_some_and(|t| t >= 0.7),
            |c, v| chase(c, v, 14.0, 1.2, 0.3),
        ),
        shot(
            "m05_parachute",
            |m| m.since("parachute").is_some_and(|t| t >= 5.0),
            |c, v| chase(c, v, 115.0, 0.8, -0.12),
        ),
        shot(
            "m06_heat_shield_away",
            |m| m.since("heat shield away").is_some_and(|t| t >= 1.6),
            |c, v| chase(c, v, 16.0, 2.0, -0.35),
        ),
        shot(
            "m07_over_gale_crater",
            |m| m.since("heat shield away").is_some_and(|t| t >= 30.0),
            |c, v| chase(c, v, 140.0, 2.6, 0.15),
        ),
        shot(
            "m08_backshell_away",
            |m| m.since("backshell away").is_some_and(|t| t >= 1.4),
            |c, v| chase(c, v, 24.0, 1.0, 0.25),
        ),
        shot(
            "m09_powered_descent",
            |m| m.since("backshell away").is_some_and(|t| t >= 30.0),
            |c, v| chase(c, v, 22.0, 2.4, -0.1),
        ),
        MarsShot {
            name: "m10_sky_crane",
            when: |m| m.since("sky crane").is_some_and(|t| t >= 7.0),
            view: |c, v| chase(c, v, 30.0, 0.0, 0.0),
            rover: true,
            ground: Some(DVec3::new(-26.0, 1.7, -18.0)),
        },
        MarsShot {
            name: "m11_flyaway",
            when: |m| m.since("bridles cut").is_some_and(|t| t >= 2.5),
            view: |c, v| chase(c, v, 30.0, 0.0, 0.0),
            rover: false,
            ground: Some(DVec3::new(-30.0, 1.7, -22.0)),
        },
        MarsShot {
            name: "m12_rover_in_gale_crater",
            when: |m| m.since("touchdown").is_some_and(|t| t >= 24.0),
            view: |c, v| chase(c, v, 30.0, 0.0, 0.0),
            rover: true,
            ground: Some(DVec3::new(4.2, 1.2, -5.8)),
        },
        MarsShot {
            name: "m13_mount_sharp",
            when: |m| m.since("touchdown").is_some_and(|t| t >= 26.0),
            view: |c, v| chase(c, v, 30.0, 0.0, 0.0),
            rover: true,
            ground: Some(DVec3::new(-3.0, 1.6, -7.5)),
        },
    ]
}

/// The Sun's height over the landing site, degrees, and whether it is past noon there.
fn sun_at_site(space: &engine_space::SpaceState) -> Option<(f64, bool)> {
    let mars = space.body("Mars")?;
    let sun = space.body("Sun")?;
    let (lat, lon) = rocket_range::mars::msl::TARGET;
    let up = mars.world_rotation * engine_space::dir_from_lat_lon(lat, lon);
    let to_sun = (sun.world_position - mars.world_position).normalize();
    let pole = mars.world_rotation * DVec3::Y;
    let east = pole.cross(up).normalize();
    Some((up.dot(to_sun).asin().to_degrees(), to_sun.dot(east) < 0.0))
}

/// The Mars landing's film: the clock set to a Gale crater afternoon (MSL landed at about
/// 3 p.m. local time), the lander spawned at its entry interface, then the pictures down to
/// the rover standing on the crater floor.
#[allow(clippy::too_many_arguments)]
fn run_mars(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    missions: Query<&MarsLanding>,
    bodies: Query<&Transform, With<Rocket>>,
    all: Query<Entity, With<Rocket>>,
    space: Option<Res<engine_space::SpaceState>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
    ground: Option<Res<engine::world::Ground>>,
) {
    film.frames += 1;
    if film.frames > 400_000 {
        exit.write(AppExit::Success);
        return;
    }
    let m = missions.iter().next();
    if m.is_none() {
        commands.insert_resource(RenderPaused);
        // An afternoon at Gale first (the Sun 35-50° up in the west).
        if !film.launched {
            let Some((sun, afternoon)) = space.as_deref().and_then(sun_at_site) else {
                return;
            };
            if film.frames.is_multiple_of(2) {
                return;
            }
            if !(afternoon && (32.0..50.0).contains(&sun)) {
                clock.seconds += 900.0;
                return;
            }
            engine::core::log::info!("film: Gale crater afternoon, the Sun {sun:.0}° up");
            film.launched = true;
        }
        // Then the lander at its entry interface (tried again until the world is ready).
        if film.frames.is_multiple_of(30) {
            for e in &all {
                commands.entity(e).despawn();
            }
            range.ship = None;
            commands.queue(|world: &mut World| {
                if rocket_range::mars::spawn_at_entry(world).is_none() {
                    engine::core::log::info!("film: Mars lander not spawned yet");
                }
            });
        }
        return;
    }
    let m = m.expect("the landing");
    let list = mars_shots();
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    // The camera on the descent stage, or once let go, the rover.
    let follow = if shot.rover { m.rover } else { m.descent_stage };
    if let Some(e) = follow.filter(|e| bodies.contains(*e)) {
        range.ship = Some(e);
    }
    if film.frames.is_multiple_of(20_000) {
        engine::core::log::info!("film: Mars {:?} at {:.0} s", m.phase, m.t);
    }
    let due = (shot.when)(m);
    time.set_source(TimeSource::Manual {
        step_secs: if due { SETTLE_S } else { 1.0 / 60.0 },
    });
    if !due {
        commands.insert_resource(RenderPaused);
        return;
    }
    commands.remove_resource::<RenderPaused>();
    if film.waited == 0 {
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
        if let (Some(off), Some(tf)) = (shot.ground, range.ship.and_then(|s| bodies.get(s).ok())) {
            let mut at = DVec3::new(
                tf.translation.x + off.x,
                tf.translation.y,
                tf.translation.z + off.z,
            );
            if let Some(g) = ground.as_deref().and_then(|g| g.0.height(at)) {
                at.y = g;
            }
            at.y += off.y;
            view.fixed_at = Some(at);
        }
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.backdrop = None;
        view.backdrop_ship = None;
        view.fixed_at = None;
    }
}

/// What a picture of the Mars trip is taken on.
struct TripSeen<'a> {
    g: Option<&'a AscentGuidance>,
    trip: Option<&'a MarsTrip>,
    /// Space clock.
    t: f64,
    /// Frames since the Atlas stood on the pad.
    frames: u64,
}

impl TripSeen<'_> {
    fn flown(&self, s: f64) -> bool {
        self.g.is_some_and(|g| g.elapsed_s >= s)
    }

    /// Seconds since the ascent's event `what`.
    fn after(&self, what: &str) -> Option<f64> {
        let g = self.g?;
        g.event(what).map(|e| g.elapsed_s - e.sample.t)
    }

    fn since(&self, what: &str) -> Option<f64> {
        self.trip.and_then(|m| m.since(what, self.t))
    }

    /// Seconds the burn `name` has been firing (while it fires).
    fn firing(&self, name: &str) -> Option<f64> {
        let b = self.trip?.burn_progress().filter(|b| b.name == name)?;
        (self.t >= b.ignite).then_some(self.t - b.ignite)
    }
}

struct TripShot {
    name: &'static str,
    when: fn(&TripSeen) -> bool,
    view: fn(&mut RangeCamera, &mut ViewState),
}

/// Where the pad's pictures are taken from.
const TRIP_PAD_EYE: DVec3 = DVec3::new(-95.0, 22.0, 200.0);

fn trip_shots() -> Vec<TripShot> {
    vec![
        TripShot {
            name: "t01_atlas_on_the_pad",
            when: |s| s.g.is_none() && s.frames >= 90,
            view: |c, v| {
                chase(c, v, 200.0, 0.0, 0.0);
                v.fixed_at = Some(TRIP_PAD_EYE);
            },
        },
        TripShot {
            name: "t02_liftoff",
            when: |s| s.flown(5.0),
            view: |c, v| {
                chase(c, v, 200.0, 0.0, 0.0);
                v.fixed_at = Some(TRIP_PAD_EYE);
            },
        },
        TripShot {
            name: "t03_on_four_solids",
            when: |s| s.flown(40.0),
            view: |c, v| chase(c, v, 230.0, 2.2, -0.25),
        },
        TripShot {
            name: "t04_solids_away",
            when: |s| s.after("stage 3").is_some_and(|a| a >= 1.5),
            view: |c, v| chase(c, v, 150.0, 2.8, 0.3),
        },
        TripShot {
            name: "t05_fairing_away",
            when: |s| s.after("stage 4").is_some_and(|a| a >= 1.2),
            view: |c, v| chase(c, v, 70.0, 1.2, 0.25),
        },
        TripShot {
            name: "t06_booster_away",
            when: |s| s.after("stage 5").is_some_and(|a| a >= 4.0),
            view: |c, v| chase(c, v, 75.0, 2.6, 0.2),
        },
        TripShot {
            name: "t07_centaur_over_earth",
            when: |s| s.flown(450.0),
            view: |c, v| chase(c, v, 45.0, 3.6, 0.5),
        },
        TripShot {
            name: "t08_parking_orbit",
            when: |s| s.trip.is_some_and(|m| s.t > m.launch_t + 1_200.0),
            view: |c, v| behind(c, v, "Earth", 40.0, 0.4, 0.15),
        },
        TripShot {
            name: "t09_burn_to_mars",
            when: |s| s.firing("TMI").is_some_and(|f| f >= 200.0),
            view: |c, v| chase(c, v, 45.0, 2.6, 0.22),
        },
        TripShot {
            name: "t10_spacecraft_separation",
            when: |s| s.since("separation").is_some_and(|a| a >= 25.0),
            view: |c, v| chase(c, v, 30.0, 1.0, 0.3),
        },
        TripShot {
            name: "t11_leaving_earth",
            when: |s| s.since("separation").is_some_and(|a| a >= 5.0 * 3_600.0),
            view: |c, v| behind(c, v, "Earth", 20.0, 0.25, 0.12),
        },
        TripShot {
            name: "t12_first_correction",
            when: |s| s.firing("TCM-1").is_some_and(|f| f >= 60.0),
            view: |c, v| chase(c, v, 18.0, 2.4, 0.25),
        },
        TripShot {
            name: "t13_cruise",
            when: |s| s.trip.is_some_and(|m| s.t > m.launch_t + 120.0 * 86_400.0),
            view: |c, v| behind(c, v, "Sun", 16.0, 2.6, 0.35),
        },
        TripShot {
            name: "t14_mars_ahead",
            when: |s| {
                s.trip
                    .and_then(|m| m.target)
                    .is_some_and(|a| s.t > a.t - 4.0 * 3_600.0)
            },
            view: |c, v| behind(c, v, "Mars", 16.0, 0.2, 0.08),
        },
        TripShot {
            name: "t15_cruise_stage_away",
            when: |s| s.since("cruise stage away").is_some_and(|a| a >= 4.0),
            view: |c, v| chase(c, v, 16.0, 2.0, 0.3),
        },
        TripShot {
            name: "t16_balance_masses_away",
            when: |s| {
                s.since("cruise balance masses away")
                    .is_some_and(|a| a >= 2.0)
            },
            view: |c, v| behind(c, v, "Mars", 14.0, 1.2, 0.3),
        },
    ]
}

/// The whole trip's film: the clock to MSL's launch, the Atlas on the pad, then the trip's
/// pictures and the landing's.
#[allow(clippy::too_many_arguments)]
fn run_trip(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    guidance: Query<&AscentGuidance>,
    trips: Query<&MarsTrip>,
    landings: Query<&MarsLanding>,
    bodies: Query<&Transform, With<Rocket>>,
    all: Query<Entity, With<Rocket>>,
    planets: Option<Res<TripPlanets>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
    ground: Option<Res<engine::world::Ground>>,
) {
    film.frames += 1;
    if film.frames > 4_000_000 {
        exit.write(AppExit::Success);
        return;
    }
    // The clock to the launch, and the Atlas on the pad.
    let Some((launch, azimuth)) = planets.as_deref().and_then(msl_launch) else {
        return;
    };
    if !film.windowed {
        for e in &all {
            commands.entity(e).despawn();
        }
        clock.seconds = launch - 10.0;
        clock.warp = 1.0;
        commands.queue(|world: &mut World| {
            engine_space::travel_home(world, 0.05);
        });
        let ship = crate::spawn_ship(&mut commands, &range);
        commands.queue(move |world: &mut World| {
            if let Some(mut r) = world.get_mut::<Rocket>(ship) {
                ready_launcher(&mut r);
            }
        });
        range.ship = Some(ship);
        film.windowed = true;
        return;
    }
    let Some(ship) = range.ship.filter(|s| bodies.contains(*s)) else {
        return;
    };
    film.on_pad += 1;
    let trip_list = trip_shots();
    let landing_list = mars_shots();
    let landing = landings.iter().next();
    if guidance
        .get(ship)
        .is_ok_and(|g| g.phase == AscentPhase::Failed)
        || trips.get(ship).is_ok_and(|m| m.phase == TripPhase::Failed)
    {
        engine::core::log::warn!("film: the trip failed");
        exit.write(AppExit::Success);
        return;
    }
    // Liftoff once the pad's picture is in.
    if film.shot >= 1 && !film.launched {
        film.launched = true;
        commands
            .entity(ship)
            .insert((atlas_ascent(azimuth), MarsAfterOrbit { launch_t: launch }));
    }
    let (name, due) = if let Some(shot) = trip_list.get(film.shot) {
        let seen = TripSeen {
            g: guidance.get(ship).ok().filter(|_| film.launched),
            trip: trips.get(ship).ok(),
            t: clock.seconds,
            frames: film.on_pad,
        };
        (shot.name.to_string(), (shot.when)(&seen))
    } else if let Some(shot) = landing_list.get(film.shot - trip_list.len()) {
        let Some(m) = landing else {
            commands.insert_resource(RenderPaused);
            time.set_source(TimeSource::Manual {
                step_secs: 1.0 / 60.0,
            });
            return;
        };
        let follow = if shot.rover { m.rover } else { m.descent_stage };
        if let Some(e) = follow.filter(|e| bodies.contains(*e)) {
            range.ship = Some(e);
        }
        (format!("t{}", shot.name), (shot.when)(m))
    } else {
        exit.write(AppExit::Success);
        return;
    };
    if film.frames.is_multiple_of(20_000) {
        let phase = trips.get(ship).map(|m| m.phase).ok();
        engine::core::log::info!("film: trip {phase:?}, next picture {name}");
    }
    time.set_source(TimeSource::Manual {
        step_secs: if due || !film.launched {
            SETTLE_S
        } else {
            1.0 / 60.0
        },
    });
    if !due {
        // The pad is drawn while the view settles before its picture.
        if film.launched {
            commands.insert_resource(RenderPaused);
        }
        return;
    }
    commands.remove_resource::<RenderPaused>();
    clock.warp = 1.0;
    if film.waited == 0 {
        if let Some(shot) = trip_list.get(film.shot) {
            for mut c in &mut cams {
                (shot.view)(&mut c, &mut view);
            }
        } else if let Some(shot) = landing_list.get(film.shot - trip_list.len()) {
            for mut c in &mut cams {
                (shot.view)(&mut c, &mut view);
            }
            if let (Some(off), Some(tf)) =
                (shot.ground, range.ship.and_then(|s| bodies.get(s).ok()))
            {
                let mut at = DVec3::new(
                    tf.translation.x + off.x,
                    tf.translation.y,
                    tf.translation.z + off.z,
                );
                if let Some(g) = ground.as_deref().and_then(|g| g.0.height(at)) {
                    at.y = g;
                }
                at.y += off.y;
                view.fixed_at = Some(at);
            }
        }
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.map = false;
        view.backdrop = None;
        view.backdrop_ship = None;
        view.fixed_at = None;
    }
}

/// What a picture of Juno's trip is taken on.
struct JunoSeen<'a> {
    g: Option<&'a AscentGuidance>,
    trip: Option<&'a JunoTrip>,
    t: f64,
    frames: u64,
}

impl JunoSeen<'_> {
    fn flown(&self, s: f64) -> bool {
        self.g.is_some_and(|g| g.elapsed_s >= s)
    }

    fn after(&self, what: &str) -> Option<f64> {
        let g = self.g?;
        g.event(what).map(|e| g.elapsed_s - e.sample.t)
    }

    fn since(&self, what: &str) -> Option<f64> {
        self.trip.and_then(|m| m.since(what, self.t))
    }

    fn firing(&self, name: &str) -> Option<f64> {
        let b = self.trip?.burn_progress().filter(|b| b.name == name)?;
        (self.t >= b.ignite).then_some(self.t - b.ignite)
    }

    /// The space clock moment `what` came.
    fn mark(&self, what: &str) -> Option<f64> {
        self.since(what).map(|a| self.t - a)
    }

    /// When the Earth flyby is due: as the path goes once in Earth's sphere, else the plan's.
    fn flyby_due(&self) -> Option<f64> {
        let m = self.trip.filter(|m| m.flyby.is_none())?;
        m.low_point_due().or(m.plan.map(|p| p.flyby_t))
    }

    /// When perijove 0 is due: as the path goes once in Jupiter's sphere (it comes nearly two
    /// weeks before the plan's, which holds Juno's date), else the plan's.
    fn perijove_due(&self) -> Option<f64> {
        let m = self
            .trip
            .filter(|m| m.flyby.is_some() && m.perijoves.is_empty())?;
        m.low_point_due().or(m.plan.map(|p| p.pj0_t))
    }
}

/// When a picture of Juno's trip is taken.
enum Want {
    /// Once this holds.
    If(fn(&JunoSeen) -> bool),
    /// At this space clock moment, once known: the warp slows to arrive there at real time.
    At(fn(&JunoSeen) -> Option<f64>),
}

struct JunoShot {
    name: &'static str,
    when: Want,
    view: fn(&mut RangeCamera, &mut ViewState),
}

fn juno_shots() -> Vec<JunoShot> {
    const DAY: f64 = 86_400.0;
    vec![
        JunoShot {
            name: "j01_atlas_551_on_the_pad",
            when: Want::If(|s| s.g.is_none() && s.frames >= 90),
            view: |c, v| {
                chase(c, v, 200.0, 0.0, 0.0);
                v.fixed_at = Some(TRIP_PAD_EYE);
            },
        },
        JunoShot {
            name: "j02_liftoff",
            when: Want::If(|s| s.flown(4.0)),
            view: |c, v| {
                chase(c, v, 200.0, 0.0, 0.0);
                v.fixed_at = Some(TRIP_PAD_EYE);
            },
        },
        JunoShot {
            name: "j03_on_five_solids",
            when: Want::If(|s| s.flown(35.0)),
            view: |c, v| chase(c, v, 230.0, 2.0, -0.2),
        },
        JunoShot {
            name: "j04_solids_away",
            when: Want::If(|s| s.after("stage 3").is_some_and(|a| a >= 1.5)),
            view: |c, v| chase(c, v, 150.0, 2.6, 0.3),
        },
        JunoShot {
            name: "j05_fairing_away",
            when: Want::If(|s| s.after("stage 4").is_some_and(|a| a >= 1.2)),
            view: |c, v| chase(c, v, 40.0, 1.0, 0.25),
        },
        JunoShot {
            name: "j06_centaur_over_earth",
            when: Want::If(|s| s.flown(420.0)),
            view: |c, v| chase(c, v, 45.0, 3.4, 0.45),
        },
        JunoShot {
            name: "j07_parking_orbit",
            when: Want::At(|s| s.trip.map(|m| m.launch_t + 1_200.0)),
            view: |c, v| behind(c, v, "Earth", 40.0, 0.4, 0.15),
        },
        JunoShot {
            name: "j08_burn_out_of_earth_orbit",
            when: Want::If(|s| s.firing("TMI").is_some_and(|f| f >= 240.0)),
            view: |c, v| chase(c, v, 45.0, 2.5, 0.22),
        },
        JunoShot {
            name: "j09_spacecraft_separation",
            when: Want::At(|s| s.mark("separation").map(|t| t + 25.0)),
            view: |c, v| chase(c, v, 22.0, 1.0, 0.3),
        },
        JunoShot {
            name: "j10_wings_unfolding",
            when: Want::At(|s| s.mark("solar arrays out").map(|t| t + 45.0)),
            view: |c, v| chase(c, v, 30.0, 0.7, 0.55),
        },
        JunoShot {
            name: "j11_wings_out",
            when: Want::At(|s| s.mark("solar arrays out").map(|t| t + 3_600.0)),
            view: |c, v| behind(c, v, "Earth", 34.0, 0.3, 0.2),
        },
        JunoShot {
            name: "j12_deep_space_burn",
            when: Want::If(|s| s.firing("DSM-1").is_some_and(|f| f >= 600.0)),
            view: |c, v| chase(c, v, 30.0, 2.4, 0.35),
        },
        JunoShot {
            name: "j13_beyond_mars_orbit",
            when: Want::At(|s| {
                s.trip
                    .and_then(|m| m.burns.iter().find(|b| b.name == "DSM-2"))
                    .map(|b| b.cutoff + 10.0 * DAY)
            }),
            view: |c, v| behind(c, v, "Sun", 30.0, 2.6, 0.3),
        },
        JunoShot {
            name: "j14_earth_ahead",
            when: Want::At(|s| s.flyby_due().map(|t| t - 10.0 * 3_600.0)),
            view: |c, v| behind(c, v, "Earth", 30.0, 0.15, 0.1),
        },
        JunoShot {
            name: "j15_earth_flyby",
            when: Want::At(|s| s.flyby_due().map(|t| t - 300.0)),
            view: |c, v| behind(c, v, "Earth", 36.0, 0.5, 0.25),
        },
        JunoShot {
            name: "j16_leaving_earth",
            when: Want::At(|s| s.mark("Earth flyby").map(|t| t + 8.0 * 3_600.0)),
            view: |c, v| behind(c, v, "Earth", 30.0, 0.2, 0.12),
        },
        JunoShot {
            name: "j17_cruise_to_jupiter",
            when: Want::At(|s| s.trip.map(|m| m.launch_t + 3.5 * 365.25 * DAY)),
            view: |c, v| behind(c, v, "Sun", 30.0, 2.4, 0.3),
        },
        JunoShot {
            name: "j18_jupiter_ahead",
            when: Want::At(|s| s.perijove_due().map(|t| t - 4.0 * DAY)),
            view: |c, v| behind(c, v, "Jupiter", 30.0, 0.15, 0.08),
        },
        JunoShot {
            name: "j19_over_the_north_pole",
            when: Want::At(|s| s.perijove_due().map(|t| t - 2.0 * 3_600.0)),
            view: |c, v| behind(c, v, "Jupiter", 32.0, 0.4, 0.2),
        },
        JunoShot {
            name: "j20_orbit_insertion",
            when: Want::If(|s| s.firing("JOI").is_some_and(|f| f >= 900.0)),
            view: |c, v| behind(c, v, "Jupiter", 30.0, 0.9, 0.25),
        },
        JunoShot {
            name: "j21_in_orbit",
            when: Want::At(|s| s.mark("in orbit").map(|t| t + 3.0 * 3_600.0)),
            view: |c, v| behind(c, v, "Jupiter", 30.0, 0.2, 0.1),
        },
        JunoShot {
            name: "j22_apojove",
            when: Want::At(|s| s.mark("in orbit").map(|t| t + 26.0 * DAY)),
            view: |c, v| behind(c, v, "Jupiter", 30.0, 0.1, 0.05),
        },
        JunoShot {
            name: "j23_perijove_1",
            when: Want::At(|s| {
                let m = s.trip.filter(|m| m.perijoves.len() == 1)?;
                m.low_point_due().map(|t| t - 1_800.0)
            }),
            view: |c, v| behind(c, v, "Jupiter", 34.0, 0.6, 0.3),
        },
    ]
}

/// Juno's film: the clock to its launch, the Atlas V 551 on the pad, then the trip's
/// pictures to perijove 1.
#[allow(clippy::too_many_arguments)]
fn run_juno(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    guidance: Query<&AscentGuidance>,
    trips: Query<&JunoTrip>,
    bodies: Query<&Transform, With<Rocket>>,
    all: Query<Entity, With<Rocket>>,
    planets: Option<Res<TripPlanets>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
    mut azimuth: Local<Option<f32>>,
) {
    film.frames += 1;
    if film.frames > 6_000_000 {
        exit.write(AppExit::Success);
        return;
    }
    let launch = rocket_range::juno::launch_t();
    if azimuth.is_none() {
        let Some((_, az, _)) = planets.as_deref().and_then(rocket_range::juno::juno_launch) else {
            return;
        };
        *azimuth = Some(az);
    }
    let az = azimuth.unwrap_or(90.0);
    if !film.windowed {
        for e in &all {
            commands.entity(e).despawn();
        }
        clock.seconds = launch - 10.0;
        clock.warp = 1.0;
        commands.queue(|world: &mut World| {
            engine_space::travel_home(world, 0.05);
        });
        let ship = crate::spawn_ship(&mut commands, &range);
        range.ship = Some(ship);
        film.windowed = true;
        return;
    }
    let Some(ship) = range.ship.filter(|s| bodies.contains(*s)) else {
        return;
    };
    film.on_pad += 1;
    let list = juno_shots();
    if guidance
        .get(ship)
        .is_ok_and(|g| g.phase == AscentPhase::Failed)
        || trips.get(ship).is_ok_and(|m| m.phase == JunoPhase::Failed)
    {
        engine::core::log::warn!("film: the trip failed");
        exit.write(AppExit::Success);
        return;
    }
    if film.shot >= 1 && !film.launched {
        film.launched = true;
        commands.entity(ship).insert((
            rocket_range::juno::juno_ascent(az),
            JunoAfterOrbit { launch_t: launch },
        ));
    }
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    let seen = JunoSeen {
        g: guidance.get(ship).ok().filter(|_| film.launched),
        trip: trips.get(ship).ok(),
        t: clock.seconds,
        frames: film.on_pad,
    };
    let due = match shot.when {
        Want::If(f) => f(&seen),
        Want::At(f) => {
            let at = f(&seen);
            match at {
                Some(a) => commands.insert_resource(rocket_range::juno::WarpTo(a)),
                None => commands.remove_resource::<rocket_range::juno::WarpTo>(),
            }
            at.is_some_and(|a| seen.t >= a)
        }
    };
    if due {
        // Hold the clock at real time while the picture settles.
        commands.insert_resource(rocket_range::juno::WarpTo(seen.t));
    } else if matches!(shot.when, Want::If(_)) {
        commands.remove_resource::<rocket_range::juno::WarpTo>();
    }
    if film.frames.is_multiple_of(20_000) {
        let phase = trips.get(ship).map(|m| m.phase).ok();
        engine::core::log::info!("film: Juno {phase:?}, next picture {}", shot.name);
    }
    time.set_source(TimeSource::Manual {
        step_secs: if due || !film.launched {
            SETTLE_S
        } else {
            1.0 / 60.0
        },
    });
    if !due {
        if film.launched {
            commands.insert_resource(RenderPaused);
        }
        return;
    }
    commands.remove_resource::<RenderPaused>();
    clock.warp = 1.0;
    if film.waited == 0 {
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.map = false;
        view.backdrop = None;
        view.backdrop_ship = None;
        view.fixed_at = None;
    }
}

/// What a picture of Starship's flight goes by.
struct ShipSeen<'a> {
    ascent: &'a AscentGuidance,
    booster: Option<&'a LandingGuidance>,
    ship: Option<&'a BellyflopGuidance>,
    flight: Option<&'a StarshipFlight>,
    frames: u64,
}

impl ShipSeen<'_> {
    fn flown(&self, s: f64) -> bool {
        self.ascent.phase != AscentPhase::Prelaunch && self.ascent.elapsed_s >= s
    }

    fn since(&self, what: &str) -> Option<f64> {
        self.ascent
            .event(what)
            .map(|e| self.ascent.elapsed_s - e.sample.t)
    }

    fn home_since(&self, what: &str) -> Option<f64> {
        let l = self.booster?;
        l.event(what).map(|e| l.elapsed_s - e.sample.t)
    }

    fn home(&self, phase: LandingPhase) -> Option<&engine_vehicles::rocket::LandingSample> {
        self.booster
            .filter(|l| l.phase == phase)
            .and_then(|l| l.track.last())
    }

    fn back(&self, phase: BellyflopPhase) -> Option<&engine_vehicles::rocket::BellyflopSample> {
        self.ship
            .filter(|b| b.phase == phase)
            .and_then(|b| b.track.last())
    }

    fn back_since(&self, what: &str) -> Option<f64> {
        let b = self.ship?;
        b.event(what).map(|e| b.elapsed_s - e.sample.t)
    }
}

/// One picture of Starship's flight: of the ship or of the booster.
struct StarshipShot {
    name: &'static str,
    booster: bool,
    when: fn(&ShipSeen) -> bool,
    view: fn(&mut RangeCamera, &mut ViewState),
}

/// A camera standing on the ground `at` (from the launch mount's middle).
fn by_the_tower(v: &mut ViewState, at: DVec3) {
    v.map = false;
    v.backdrop = None;
    v.backdrop_ship = None;
    v.fixed_at = Some(at);
}

/// Where the cameras on the ground stand for the pad and the catch.
const SHIP_PAD_EYE: DVec3 = DVec3::new(230.0, 18.0, 330.0);
const CATCH_EYE: DVec3 = DVec3::new(150.0, 60.0, 190.0);

fn starship_shots() -> Vec<StarshipShot> {
    let ship = |name, when, view| StarshipShot {
        name,
        booster: false,
        when,
        view,
    };
    let booster = |name, when, view| StarshipShot {
        name,
        booster: true,
        when,
        view,
    };
    vec![
        ship(
            "s01_on_the_mount",
            |s| s.frames >= 60,
            |c, v| {
                by_the_tower(v, SHIP_PAD_EYE);
                c.distance = 300.0;
            },
        ),
        ship(
            "s02_liftoff",
            |s| s.flown(7.0),
            |_, v| by_the_tower(v, SHIP_PAD_EYE),
        ),
        ship(
            "s03_thirty_three_raptors",
            |s| s.flown(40.0),
            |c, v| chase(c, v, 260.0, 2.3, -0.3),
        ),
        ship(
            "s04_max_q",
            |s| s.flown(62.0),
            |c, v| chase(c, v, 300.0, 1.2, 0.15),
        ),
        ship(
            "s05_hot_staging",
            |s| s.since("stage 3").is_some_and(|t| t > 1.5),
            |c, v| chase(c, v, 220.0, 1.7, 0.2),
        ),
        booster(
            "s06_flip",
            |s| s.home_since("flip").is_some_and(|t| t > 6.0),
            |c, v| chase(c, v, 240.0, 2.4, 0.3),
        ),
        booster(
            "s07_boostback_burn",
            |s| s.home_since("boostback start").is_some_and(|t| t > 15.0),
            |c, v| chase(c, v, 260.0, 1.0, 0.25),
        ),
        ship(
            "s08_ship_on_six_raptors",
            |s| s.flown(270.0),
            |c, v| chase(c, v, 140.0, 2.6, 0.25),
        ),
        booster(
            "s09_grid_fins",
            |s| {
                s.home(LandingPhase::Glide)
                    .is_some_and(|x| x.altitude_m < 15_000.0)
            },
            |c, v| chase(c, v, 150.0, 2.2, 0.6),
        ),
        booster(
            "s10_landing_burn",
            |s| {
                s.home(LandingPhase::LandingBurn)
                    .is_some_and(|x| x.height_m < 1_200.0)
            },
            |c, v| chase(c, v, 220.0, 1.1, 0.1),
        ),
        booster(
            "s11_into_the_arms",
            |s| {
                s.home(LandingPhase::LandingBurn)
                    .is_some_and(|x| x.height_m < 40.0)
            },
            |_, v| by_the_tower(v, CATCH_EYE),
        ),
        booster(
            "s12_caught",
            |s| s.home_since("caught").is_some_and(|t| t > 4.0),
            |_, v| by_the_tower(v, CATCH_EYE),
        ),
        booster(
            "s13_in_the_chopsticks",
            |s| s.home_since("caught").is_some_and(|t| t > 6.0),
            |c, v| chase(c, v, 150.0, 2.5, 0.15),
        ),
        ship(
            "s14_coast",
            |s| {
                s.flight.and_then(|f| f.caught).is_some() && s.back(BellyflopPhase::Coast).is_some()
            },
            |c, v| behind(c, v, "Earth", 120.0, 0.5, 0.2),
        ),
        ship(
            "s15_entry",
            |s| {
                s.back(BellyflopPhase::Entry)
                    .is_some_and(|x| x.altitude_m < 85_000.0)
            },
            |c, v| chase(c, v, 140.0, 2.2, 0.35),
        ),
        ship(
            "s16_peak_heating",
            |s| {
                s.back(BellyflopPhase::Entry)
                    .is_some_and(|x| x.altitude_m < 70_000.0)
            },
            |c, v| chase(c, v, 120.0, 0.9, -0.3),
        ),
        ship(
            "s17_belly_flop",
            |s| s.back_since("belly flop").is_some_and(|t| t > 20.0),
            |c, v| chase(c, v, 130.0, 1.6, 0.3),
        ),
        ship(
            "s18_flip",
            |s| s.back_since("flip").is_some_and(|t| t > 1.5),
            |c, v| chase(c, v, 140.0, 1.3, 0.12),
        ),
        ship(
            "s19_landing_burn",
            |s| {
                s.back(BellyflopPhase::LandingBurn)
                    .is_some_and(|x| x.height_m < 120.0)
            },
            |c, v| chase(c, v, 130.0, 2.0, 0.08),
        ),
        ship(
            "s20_splashdown",
            |s| s.back_since("splashdown").is_some_and(|t| t > 1.0),
            |c, v| chase(c, v, 150.0, 2.4, 0.15),
        ),
    ]
}

/// Starship's launch: the pad's hour angle from noon, degrees (eight in the morning: the
/// Sun 12° up over the pad and 12-50° up along the ship's way down to its splashdown).
const STARSHIP_LAUNCH_HOUR_DEG: f64 = -60.0;

/// The pad's hour angle from noon, degrees (-180..180, rising through the day), with the world
/// at home and the pad at its origin.
fn pad_hour_deg(space: &engine_space::SpaceState) -> Option<f64> {
    let e = space.body("Earth")?;
    let sun = space.body("Sun")?;
    let k = (space.world_from_inertial.0 * e.spin).normalize();
    let u = (-e.world_position).normalize();
    let s = (sun.world_position - e.world_position).normalize();
    let (up, sp) = (u - k * u.dot(k), s - k * s.dot(k));
    Some(k.dot(sp.cross(up)).atan2(sp.dot(up)).to_degrees())
}

/// Starship's film: Flight 5 in daylight, both stages home.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn run_starship(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    flights: Query<(
        &AscentGuidance,
        Option<&StarshipFlight>,
        Option<&BellyflopGuidance>,
    )>,
    boosters: Query<&LandingGuidance>,
    all: Query<Entity, With<Rocket>>,
    space: Option<Res<engine_space::SpaceState>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
) {
    film.frames += 1;
    if !film.windowed {
        // Wait for the launch hour (300 s of clock turn the Earth 1.25°).
        let wait = space
            .as_deref()
            .and_then(pad_hour_deg)
            .map(|h| (h - STARSHIP_LAUNCH_HOUR_DEG).rem_euclid(360.0) >= 1.3 && film.frames < 400);
        match wait {
            Some(true) => {
                clock.seconds += 300.0;
                commands.insert_resource(RenderPaused);
            }
            Some(false) => {
                for e in &all {
                    commands.entity(e).despawn();
                }
                clock.warp = 1.0;
                let stand = range.stand_m();
                commands.queue(move |world: &mut World| {
                    engine_space::travel_home(world, stand);
                });
                range.ship = Some(crate::spawn_ship(&mut commands, &range));
                film.windowed = true;
                film.frames = 0;
            }
            None => {}
        }
        return;
    }
    let Some(ship) = range.ship else {
        return;
    };
    let list = starship_shots();
    if film.shot >= 1 && !film.launched {
        film.launched = true;
        commands
            .entity(ship)
            .insert((range.guidance(), StarshipFlight::default()));
    }
    let (g, flight, back) = flights
        .get(ship)
        .map(|(g, f, b)| (g.clone(), f.cloned(), b.cloned()))
        .unwrap_or_default();
    let home = flight
        .as_ref()
        .and_then(|f| f.booster)
        .and_then(|b| boosters.get(b).ok());
    let failed = g.phase == AscentPhase::Failed
        || home.is_some_and(|l| l.phase == LandingPhase::Failed)
        || back
            .as_ref()
            .is_some_and(|b| b.phase == BellyflopPhase::Failed);
    let Some(shot) = list.get(film.shot).filter(|_| film.frames < 600_000) else {
        exit.write(AppExit::Success);
        return;
    };
    let seen = ShipSeen {
        ascent: &g,
        booster: home,
        ship: back.as_ref(),
        flight: flight.as_ref(),
        frames: film.frames,
    };
    let due = (shot.when)(&seen) || failed;
    // The long coast is flown on rails once the booster is held, up to the entry: by the
    // same rule as the flight's test (on the way up, or over 140 km), so the film flies the
    // test's flight (rails leave out the thin air's drag and the ship's turn to its entry
    // attitude, which move the splashdown hundreds of kilometres).
    let high = g.track.last().is_some_and(|s| {
        s.altitude_m > 125_000.0 && (s.flight_path_deg > 0.0 || s.altitude_m > 140_000.0)
    });
    let coasting = flight.as_ref().and_then(|f| f.caught).is_some()
        && back
            .as_ref()
            .is_some_and(|b| b.phase == BellyflopPhase::Coast)
        && high
        && film.shot > 13;
    let warp = if coasting && !due { 100.0 } else { 1.0 };
    if clock.warp != warp {
        clock.warp = warp;
    }
    time.set_source(TimeSource::Manual {
        step_secs: 1.0 / 60.0,
    });
    if film.frames.is_multiple_of(20_000) {
        engine::core::log::info!(
            "film: Starship {:?}, next picture {}",
            back.as_ref().map(|b| b.phase),
            shot.name
        );
    }
    if !due && film.launched {
        commands.insert_resource(RenderPaused);
        return;
    }
    commands.remove_resource::<RenderPaused>();
    if !due {
        return;
    }
    if film.waited == 0 {
        range.watch = if shot.booster {
            flight.as_ref().and_then(|f| f.booster)
        } else {
            None
        };
        view.map = false;
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.fixed_at = None;
        if failed {
            film.shot = list.len();
        }
    }
}

/// What a picture of Webb's trip is taken on.
struct WebbSeen<'a> {
    g: Option<&'a AscentGuidance>,
    trip: Option<&'a WebbTrip>,
    t: f64,
    frames: u64,
}

impl WebbSeen<'_> {
    fn flown(&self, s: f64) -> bool {
        self.g.is_some_and(|g| g.elapsed_s >= s)
    }

    fn after(&self, what: &str) -> Option<f64> {
        let g = self.g?;
        g.event(what).map(|e| g.elapsed_s - e.sample.t)
    }

    fn firing(&self, name: &str) -> Option<f64> {
        let b = self.trip?.burn_progress().filter(|b| b.name == name)?;
        (self.t >= b.ignite).then_some(self.t - b.ignite)
    }

    /// The space clock moment `what` came, plus `s`.
    fn mark(&self, what: &str, s: f64) -> Option<f64> {
        self.trip
            .and_then(|m| m.since(what, self.t))
            .map(|a| self.t - a + s)
    }
}

/// When a picture of Webb's trip is taken.
enum WebbWant {
    If(fn(&WebbSeen) -> bool),
    At(fn(&WebbSeen) -> Option<f64>),
}

struct WebbShot {
    name: &'static str,
    when: WebbWant,
    view: fn(&mut RangeCamera, &mut ViewState),
}

fn webb_shots() -> Vec<WebbShot> {
    use WebbWant::{At, If};
    const H: f64 = 3_600.0;
    const DAY: f64 = 86_400.0;
    vec![
        WebbShot {
            name: "w01_ariane_5_on_the_pad",
            when: If(|s| s.g.is_none() && s.frames >= 90),
            view: |c, v| {
                chase(c, v, 200.0, 0.0, 0.0);
                v.fixed_at = Some(TRIP_PAD_EYE);
            },
        },
        WebbShot {
            name: "w02_liftoff",
            when: If(|s| s.flown(5.0)),
            view: |c, v| {
                chase(c, v, 200.0, 0.0, 0.0);
                v.fixed_at = Some(TRIP_PAD_EYE);
            },
        },
        WebbShot {
            name: "w03_on_two_solids",
            when: If(|s| s.flown(50.0)),
            view: |c, v| chase(c, v, 150.0, 2.2, -0.15),
        },
        WebbShot {
            name: "w04_boosters_away",
            when: If(|s| s.after("stage 3").is_some_and(|a| a >= 1.5)),
            view: |c, v| chase(c, v, 130.0, 2.6, 0.3),
        },
        WebbShot {
            name: "w05_fairing_opens_webb_folded",
            when: If(|s| s.after("stage 4").is_some_and(|a| a >= 1.2)),
            view: |c, v| chase(c, v, 30.0, 1.0, 0.25),
        },
        WebbShot {
            name: "w06_core_stage_away",
            when: If(|s| s.after("stage 5").is_some_and(|a| a >= 4.0)),
            view: |c, v| chase(c, v, 45.0, 2.4, 0.25),
        },
        WebbShot {
            name: "w07_upper_stage_burn",
            when: If(|s| s.flown(1_150.0)),
            view: |c, v| behind(c, v, "Earth", 30.0, 0.5, 0.2),
        },
        WebbShot {
            name: "w08_webb_separates",
            when: At(|s| s.mark("separation", 20.0)),
            view: |c, v| chase(c, v, 24.0, 0.9, 0.3),
        },
        WebbShot {
            name: "w09_solar_array_unfolds",
            when: At(|s| s.mark("solar array out", 70.0)),
            view: |c, v| sunlit(c, v, 18.0, 0.6, 0.3),
        },
        WebbShot {
            name: "w10_first_correction",
            when: If(|s| s.firing("MCC-1a").is_some_and(|f| f >= 900.0)),
            view: |c, v| sunlit(c, v, 24.0, 0.75, 0.2),
        },
        WebbShot {
            name: "w11_antenna_out_earth_behind",
            when: At(|s| s.mark("high-gain antenna out", 2.0 * H)),
            view: |c, v| behind(c, v, "Earth", 22.0, 0.3, 0.15),
        },
        WebbShot {
            name: "w12_pallets_lowering",
            when: At(|s| s.mark("sunshield pallets down", 3.0 * H)),
            view: |c, v| sunlit(c, v, 28.0, 0.85, 0.35),
        },
        WebbShot {
            name: "w13_tower_extended",
            when: At(|s| s.mark("tower extended", 7.0 * H)),
            view: |c, v| sunlit(c, v, 28.0, 1.15, 0.15),
        },
        WebbShot {
            name: "w14_covers_off_flap_out",
            when: At(|s| s.mark("sunshield covers off", 2.0 * H)),
            view: |c, v| sunlit(c, v, 32.0, 0.55, 0.45),
        },
        WebbShot {
            name: "w15_booms_reaching_out",
            when: At(|s| s.mark("sunshield booms out", 4.0 * H)),
            view: |c, v| sunlit(c, v, 36.0, 0.95, 0.5),
        },
        WebbShot {
            name: "w16_sunshield_slack",
            when: At(|s| s.mark("sunshield booms out", 2.0 * DAY)),
            view: |c, v| sunlit(c, v, 38.0, 0.35, 0.6),
        },
        WebbShot {
            name: "w17_layers_drawn_apart",
            when: At(|s| s.mark("sunshield tensioned", 6.0 * H)),
            view: |c, v| sunlit(c, v, 34.0, 1.25, 0.08),
        },
        WebbShot {
            name: "w18_sunshield_tensioned",
            when: At(|s| s.mark("sunshield tensioned", 16.0 * H)),
            view: |c, v| cold(c, v, 40.0, 0.9, 0.55),
        },
        WebbShot {
            name: "w19_sun_side",
            when: At(|s| s.mark("sunshield tensioned", 20.0 * H)),
            view: |c, v| sunlit(c, v, 36.0, 0.3, -0.5),
        },
        WebbShot {
            name: "w20_secondary_mirror_swings_out",
            when: At(|s| s.mark("secondary mirror out", 2.0 * H)),
            view: |c, v| webb_at(c, v, 24.0, DVec3::new(-0.9, 0.55, 0.75), 3.0),
        },
        WebbShot {
            name: "w21_port_wing_unfolding",
            when: At(|s| s.mark("port mirror wing in place", 2.0 * H)),
            view: |c, v| webb_at(c, v, 22.0, DVec3::new(0.25, 0.35, 1.0), 4.0),
        },
        WebbShot {
            name: "w22_mirror_complete",
            when: At(|s| s.mark("starboard mirror wing in place", 6.0 * H)),
            view: |c, v| webb_at(c, v, 26.0, DVec3::new(0.45, 0.4, 1.0), 4.0),
        },
        WebbShot {
            name: "w23_insertion_at_l2",
            when: If(|s| s.firing("MCC-2").is_some_and(|f| f >= 60.0)),
            view: |c, v| sunlit(c, v, 30.0, 0.7, 0.25),
        },
        WebbShot {
            name: "w24_orbit_round_l2_map",
            when: At(|s| s.trip.map(|m| m.launch_t + 120.0 * DAY)),
            view: |c, v| {
                chase(c, v, 45.0, 0.3, 1.1);
                v.map = true;
                c.map_distance_radii = 500.0;
            },
        },
        WebbShot {
            name: "w25_first_pictures_day",
            when: At(|s| s.mark("first pictures", 30.0)),
            view: |c, v| webb_at(c, v, 40.0, DVec3::new(0.8, 0.75, 0.9), 2.0),
        },
    ]
}

/// Webb's film: the clock to the planned launch hour on its day, the Ariane 5 on the pad,
/// then the trip's pictures to the first pictures' day.
#[allow(clippy::too_many_arguments)]
fn run_webb(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    guidance: Query<&AscentGuidance>,
    trips: Query<&WebbTrip>,
    bodies: Query<&Transform, With<Rocket>>,
    all: Query<Entity, With<Rocket>>,
    planets: Option<Res<TripPlanets>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
    mut plan: Local<Option<rocket_range::webb::WebbLaunch>>,
) {
    film.frames += 1;
    if film.frames > 6_000_000 {
        exit.write(AppExit::Success);
        return;
    }
    if plan.is_none() {
        let Some(l) = planets.as_deref().and_then(rocket_range::webb::webb_launch) else {
            return;
        };
        *plan = Some(l);
    }
    let Some(p) = *plan else {
        return;
    };
    if !film.windowed {
        for e in &all {
            commands.entity(e).despawn();
        }
        clock.seconds = p.launch - 10.0;
        clock.warp = 1.0;
        commands.queue(|world: &mut World| {
            engine_space::travel_home(world, 0.05);
        });
        let ship = crate::spawn_ship(&mut commands, &range);
        range.ship = Some(ship);
        film.windowed = true;
        return;
    }
    // After separation the ship is Webb (the trip goes with it).
    let ship = range
        .ship
        .filter(|s| bodies.contains(*s))
        .or_else(|| range.ship);
    let Some(ship) = ship else {
        return;
    };
    film.on_pad += 1;
    let list = webb_shots();
    if guidance
        .get(ship)
        .is_ok_and(|g| g.phase == AscentPhase::Failed)
        || trips.iter().any(|m| m.phase == WebbPhase::Failed)
    {
        engine::core::log::warn!("film: the trip failed");
        exit.write(AppExit::Success);
        return;
    }
    if film.shot >= 1 && !film.launched && clock.seconds >= p.launch {
        film.launched = true;
        commands.entity(ship).insert((
            rocket_range::webb::webb_ascent(p.apoapsis_m, p.azimuth_deg),
            WebbAfterOrbit { launch_t: p.launch },
        ));
    }
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    let seen = WebbSeen {
        g: guidance.get(ship).ok().filter(|_| film.launched),
        trip: trips.iter().next(),
        t: clock.seconds,
        frames: film.on_pad,
    };
    let due = match shot.when {
        WebbWant::If(f) => f(&seen),
        WebbWant::At(f) => {
            let at = f(&seen);
            match at {
                Some(a) => commands.insert_resource(rocket_range::juno::WarpTo(a)),
                None => commands.remove_resource::<rocket_range::juno::WarpTo>(),
            }
            at.is_some_and(|a| seen.t >= a)
        }
    };
    if due {
        commands.insert_resource(rocket_range::juno::WarpTo(seen.t));
    } else if matches!(shot.when, WebbWant::If(_)) {
        commands.remove_resource::<rocket_range::juno::WarpTo>();
    }
    if film.frames.is_multiple_of(20_000) {
        let phase = trips.iter().next().map(|m| m.phase);
        engine::core::log::info!("film: Webb {phase:?}, next picture {}", shot.name);
    }
    time.set_source(TimeSource::Manual {
        step_secs: if due || !film.launched {
            SETTLE_S
        } else {
            1.0 / 60.0
        },
    });
    if !due {
        if film.launched {
            commands.insert_resource(RenderPaused);
        }
        return;
    }
    commands.remove_resource::<RenderPaused>();
    clock.warp = 1.0;
    if film.waited == 0 {
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.map = false;
        view.backdrop = None;
        view.backdrop_ship = None;
        view.fixed_at = None;
    }
}

// ---------------------------------------------------------------- Apollo 11

/// What a picture of Apollo 11 is taken on: the landing, then the flight back up.
struct ApolloSeen<'a> {
    down: Option<&'a rocket_range::apollo::LunarLanding>,
    up: Option<&'a rocket_range::apollo::LunarAscent>,
    /// Ground elapsed time.
    get: f64,
}

impl ApolloSeen<'_> {
    /// Seconds since the landing's event `what`.
    fn down_since(&self, what: &str) -> Option<f64> {
        let m = self.down?;
        m.at(what).map(|t| m.t - t)
    }

    /// Seconds since the flight back up's event `what`.
    fn up_since(&self, what: &str) -> Option<f64> {
        self.up?.at(what).map(|t| self.get - t)
    }

    /// Seconds the burn `name` has been firing (while it fires).
    fn firing(&self, name: &str) -> Option<f64> {
        let m = self.up?;
        (m.burning() == Some(name))
            .then(|| self.get - m.burns.last().map_or(self.get, |b| b.ignite))
    }

    fn range(&self) -> f64 {
        self.up.map_or(f64::MAX, |m| m.range_m)
    }
}

struct ApolloShot {
    name: &'static str,
    when: fn(&ApolloSeen) -> bool,
    view: fn(&mut RangeCamera, &mut ViewState),
    /// Stand on the ground this far from the lander, m: toward the Sun (along the ground),
    /// to its left seen from the lander looking at the Sun, and up.
    ground: Option<DVec3>,
    /// Columbia behind the lander.
    columbia: bool,
}

/// Shots before this one are of the landing; the rest of the flight back up.
const APOLLO_UP_FROM: usize = 8;

fn apollo_shots() -> Vec<ApolloShot> {
    let shot = |name, when, view| ApolloShot {
        name,
        when,
        view,
        ground: None,
        columbia: false,
    };
    let on_ground = |name, when, at: DVec3| ApolloShot {
        name,
        when,
        view: |c, v| chase(c, v, 30.0, 0.0, 0.0),
        ground: Some(at),
        columbia: false,
    };
    let with_columbia = |name, when, view| ApolloShot {
        name,
        when,
        view,
        ground: None,
        columbia: true,
    };
    vec![
        shot(
            "a01_powered_descent_initiation",
            |s| s.down.is_some_and(|m| m.t >= 30.0),
            |c, v| sunlit(c, v, 34.0, 1.1, 0.05),
        ),
        shot(
            "a02_braking_over_the_sea_of_tranquility",
            |s| s.down.is_some_and(|m| m.t >= 230.0),
            |c, v| chase(c, v, 55.0, 1.9, 0.38),
        ),
        shot(
            "a03_yaw_to_windows_up",
            |s| s.down_since("windows up").is_some_and(|t| t >= 8.0),
            |c, v| chase(c, v, 26.0, 0.8, 0.15),
        ),
        shot(
            "a04_high_gate",
            |s| s.down_since("high gate").is_some_and(|t| t >= 5.0),
            |c, v| chase(c, v, 38.0, 2.8, 0.1),
        ),
        shot(
            "a05_over_west_crater",
            |s| s.down_since("P66").is_some_and(|t| t >= 14.0),
            |c, v| sunlit(c, v, 75.0, 1.0, 0.5),
        ),
        on_ground(
            "a06_low_and_slow",
            |s| {
                s.down.is_some_and(|m| {
                    m.phase == rocket_range::apollo::LmPhase::Landing
                        && m.log.last().is_some_and(|l| l.altitude_m < 25.0)
                })
            },
            DVec3::new(-10.0, 7.0, 40.0),
        ),
        on_ground(
            "a07_contact_light",
            |s| s.down_since("contact light").is_some_and(|t| t >= 0.6),
            DVec3::new(14.0, 1.6, 26.0),
        ),
        on_ground(
            "a08_tranquility_base",
            |s| s.down_since("down").is_some_and(|t| t >= 6.0),
            DVec3::new(18.0, 1.7, 24.0),
        ),
        on_ground(
            "a09_waiting_for_liftoff",
            |s| s.up.is_some() && s.get >= rocket_range::apollo::a11_up::LIFTOFF_S - 22.0,
            DVec3::new(-6.0, 1.7, -26.0),
        ),
        on_ground(
            "a10_liftoff",
            |s| s.up_since("liftoff").is_some_and(|t| t >= 2.5),
            DVec3::new(22.0, 1.7, -34.0),
        ),
        shot(
            "a11_pitch_over",
            |s| s.up_since("liftoff").is_some_and(|t| t >= 16.0),
            |c, v| chase(c, v, 28.0, 2.2, 0.05),
        ),
        shot(
            "a12_climb_over_the_mare",
            |s| s.up_since("liftoff").is_some_and(|t| t >= 200.0),
            |c, v| sunlit(c, v, 45.0, 0.8, 0.3),
        ),
        shot(
            "a13_orbit_insertion",
            |s| s.up_since("insertion").is_some_and(|t| t >= 3.0),
            |c, v| sunlit(c, v, 30.0, 0.9, 0.12),
        ),
        shot(
            "a14_csi_on_the_thrusters",
            |s| s.firing("CSI").is_some_and(|t| t >= 6.0),
            |c, v| chase(c, v, 20.0, 2.6, 0.2),
        ),
        shot(
            "a15_tpi_on_the_thrusters",
            |s| s.firing("TPI").is_some_and(|t| t >= 3.0),
            |c, v| sunlit(c, v, 22.0, 1.0, 0.1),
        ),
        with_columbia(
            "a16_braking_columbia_near",
            |s| s.range() < 150.0,
            |c, v| chase(c, v, 30.0, 0.35, 0.15),
        ),
        with_columbia(
            "a17_station_keeping",
            |s| s.range() < 50.0,
            |c, v| chase(c, v, 30.0, -0.5, 0.2),
        ),
        with_columbia(
            "a18_docking",
            |s| s.range() < 18.0,
            |c, v| chase(c, v, 26.0, 0.6, 0.1),
        ),
        shot(
            "a19_eagle_and_columbia_joined",
            |s| s.up_since("docked").is_some_and(|t| t >= 5.0),
            |c, v| sunlit(c, v, 40.0, 0.9, 0.15),
        ),
        shot(
            "a20_over_the_moon",
            |s| s.up_since("docked").is_some_and(|t| t >= 10.0),
            |c, v| sunlit(c, v, 70.0, 0.5, 0.3),
        ),
    ]
}

/// Apollo 11's film: Eagle from powered descent to Tranquility Base, then from its liftoff
/// 21 hours later to docking with Columbia, on the mission's own clock.
#[allow(clippy::too_many_arguments)]
fn run_apollo(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    downs: Query<(Entity, &rocket_range::apollo::LunarLanding)>,
    ups: Query<&rocket_range::apollo::LunarAscent>,
    bodies: Query<&Transform, With<Rocket>>,
    all: Query<Entity, With<Rocket>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
    ground: Option<Res<engine::world::Ground>>,
    space: Option<Res<engine_space::SpaceState>>,
) {
    use rocket_range::apollo::{a11_up, clock_at_get, pdi_t, spawn_at_pdi, spawn_on_surface};
    film.frames += 1;
    if film.frames > 900_000 {
        exit.write(AppExit::Success);
        return;
    }
    let list = apollo_shots();
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    let down = downs.iter().next();
    let up = ups.iter().next();
    // The landing first; once its pictures are taken, the flight back up.
    let want_up = film.shot >= APOLLO_UP_FROM;
    if (!want_up && down.is_none()) || (want_up && up.is_none()) {
        commands.insert_resource(RenderPaused);
        // The clock goes first and the spawn a few frames later: the spawn reads the
        // Moon's turn from the space state, which catches up with the clock a frame on (a
        // 21-hour jump turns the Moon 12°, 360 km of ground).
        clock.warp = 1.0;
        let target = if want_up {
            clock_at_get(a11_up::LIFTOFF_S - 60.0)
        } else {
            pdi_t() - 1.0
        };
        if film.frames % 30 == 10 {
            clock.seconds = target;
        }
        if film.frames.is_multiple_of(30) && (clock.seconds - target).abs() < 5.0 {
            for e in &all {
                commands.entity(e).despawn();
            }
            if let Some((e, _)) = down {
                commands.entity(e).despawn();
            }
            range.ship = None;
            if want_up {
                commands.queue(|world: &mut World| {
                    if spawn_on_surface(world).is_none() {
                        engine::core::log::info!("film: Eagle not on the surface yet");
                    }
                });
            } else {
                commands.queue(|world: &mut World| {
                    if spawn_at_pdi(world).is_none() {
                        engine::core::log::info!("film: Eagle not at PDI yet");
                    }
                });
            }
        }
        return;
    }
    let get = up.map_or(0.0, |m| m.get(clock.seconds));
    let seen = ApolloSeen {
        down: down.map(|d| d.1),
        up,
        get,
    };
    // The camera on Eagle (on Columbia once they are one).
    let follow = match (down, up) {
        (Some((e, _)), _) if !want_up => Some(e),
        (_, Some(m)) if bodies.contains(m.lm) => Some(m.lm),
        (_, Some(m)) => Some(m.csm),
        _ => None,
    };
    if let Some(e) = follow.filter(|e| bodies.contains(*e)) {
        range.ship = Some(e);
    }
    if film.frames.is_multiple_of(20_000) {
        engine::core::log::info!(
            "film: Apollo shot {} at {}",
            shot.name,
            rocket_range::apollo::clock_text(get)
        );
    }
    let due = (shot.when)(&seen);
    time.set_source(TimeSource::Manual {
        step_secs: if due { SETTLE_S } else { 1.0 / 60.0 },
    });
    if !due {
        commands.insert_resource(RenderPaused);
        return;
    }
    commands.remove_resource::<RenderPaused>();
    clock.warp = 1.0;
    if film.waited == 0 {
        for mut c in &mut cams {
            (shot.view)(&mut c, &mut view);
        }
        if let (Some(off), Some(tf)) = (shot.ground, range.ship.and_then(|s| bodies.get(s).ok())) {
            // Placed against the Sun, so the low morning light rakes across the picture.
            let p = tf.translation;
            let sun = space
                .as_deref()
                .and_then(|s| s.body("Sun"))
                .map_or(DVec3::X, |b| b.world_position - p);
            let toward = DVec3::new(sun.x, 0.0, sun.z).normalize_or(DVec3::X);
            let left = DVec3::Y.cross(toward);
            let flat = toward * off.x + left * off.z;
            let mut at = DVec3::new(p.x + flat.x, p.y, p.z + flat.z);
            if let Some(g) = ground.as_deref().and_then(|g| g.0.height(at)) {
                at.y = g;
            }
            at.y += off.y;
            view.fixed_at = Some(at);
        }
        view.pair = if shot.columbia {
            up.map(|m| m.csm).filter(|&c| Some(c) != range.ship)
        } else {
            None
        };
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.backdrop = None;
        view.backdrop_ship = None;
        view.fixed_at = None;
        view.pair = None;
    }
}

// ---------------------------------------------------------------- the Space Shuttle

/// What a picture of STS-133 is taken on: the flight up, then landing day.
struct ShuttleSeen<'a> {
    up: Option<&'a rocket_range::shuttle::ShuttleFlight>,
    down: Option<&'a rocket_range::shuttle::ShuttleReturn>,
    glide: Option<&'a engine_vehicles::rocket::GlideGuidance>,
    clock: f64,
    frames: u64,
}

impl ShuttleSeen<'_> {
    /// Mission elapsed time (from liftoff), or the time to it before.
    fn met(&self) -> f64 {
        self.up
            .and_then(|s| s.liftoff_clock)
            .map_or(self.clock - rocket_range::shuttle::launch_t(), |c| {
                self.clock - c
            })
    }

    fn up_since(&self, what: &str) -> Option<f64> {
        let s = self.up?;
        s.liftoff_clock?;
        s.at(what).map(|t| self.met() - t)
    }

    fn down_since(&self, what: &str) -> Option<f64> {
        self.down?.at(what).map(|c| self.clock - c)
    }

    fn glided(&self) -> Option<&engine_vehicles::rocket::GlideSample> {
        self.glide?.track.last()
    }

    fn gliding(&self, phase: engine_vehicles::rocket::GlidePhase) -> bool {
        self.glide.is_some_and(|g| g.phase == phase)
    }
}

/// Where a picture of the Shuttle is taken from.
enum Eye {
    /// Going with the orbiter (or the stack).
    With(fn(&mut RangeCamera, &mut ViewState)),
    /// Standing on the ground at a fixed spot (world, the pad's frame).
    At(fn() -> DVec3),
    /// Standing on the ground near the orbiter: along the runway, across it (right of a
    /// landing on 15) and up, m.
    Near(DVec3),
}

struct ShuttleShot {
    name: &'static str,
    when: fn(&ShuttleSeen) -> bool,
    eye: Eye,
}

/// Pictures before this one are of the flight up; the rest of landing day.
const SHUTTLE_DOWN_FROM: usize = 10;

/// A spot by runway 15: `s` along from its threshold, `c` across, `h` over the ground.
fn by_the_runway(s: f64, c: f64, h: f64) -> DVec3 {
    rocket_range::cape::strip().point(s, c, h)
}

fn shuttle_shots() -> Vec<ShuttleShot> {
    use engine_vehicles::rocket::GlidePhase as P;
    let with = |name, when, view| ShuttleShot {
        name,
        when,
        eye: Eye::With(view),
    };
    let at = |name, when, spot| ShuttleShot {
        name,
        when,
        eye: Eye::At(spot),
    };
    vec![
        // The flight up, 24 February 2011, 21:53:24 UTC: the Sun low in the west-south-west.
        at(
            "d01_discovery_on_pad_39a",
            |s| s.frames > 40 && s.met() >= -8.4,
            || DVec3::new(-250.0, 26.0, 175.0),
        ),
        at(
            "d02_main_engine_start",
            |s| s.met() >= -2.5,
            || DVec3::new(-95.0, 7.0, 118.0),
        ),
        at(
            "d03_liftoff",
            |s| s.met() >= 3.0,
            || DVec3::new(-150.0, 5.0, 150.0),
        ),
        at(
            "d04_roll_program",
            |s| s.met() >= 15.0,
            || DVec3::new(-950.0, 25.0, 760.0),
        ),
        with(
            "d05_max_q",
            |s| s.met() >= 58.0,
            |c, v| chase(c, v, 170.0, 2.4, 0.06),
        ),
        with(
            "d06_booster_separation",
            |s| s.met() >= 126.5,
            |c, v| chase(c, v, 190.0, 1.9, 0.22),
        ),
        with(
            "d07_heads_up_over_the_atlantic",
            |s| s.met() >= 352.0,
            |c, v| sunlit(c, v, 120.0, 0.9, 0.22),
        ),
        with(
            "d08_main_engine_cut_off",
            |s| s.up_since("MECO").is_some_and(|t| t >= 3.0),
            |c, v| chase(c, v, 95.0, 2.6, 0.3),
        ),
        with(
            "d09_tank_separation",
            |s| {
                s.up_since("external tank separation")
                    .is_some_and(|t| t >= 9.0)
            },
            |c, v| chase(c, v, 150.0, 1.2, 0.45),
        ),
        with(
            "d10_oms_2",
            |s| s.up_since("OMS-2 ignition").is_some_and(|t| t >= 25.0),
            |c, v| sunlit(c, v, 48.0, 2.6, 0.15),
        ),
        // Landing day, 9 March 2011.
        with(
            "d11_deorbit_burn",
            |s| {
                s.down_since("deorbit burn ignition")
                    .is_some_and(|t| t >= 60.0)
            },
            |c, v| sunlit(c, v, 46.0, 2.4, 0.15),
        ),
        with(
            "d12_nose_up_for_entry",
            |s| s.gliding(P::Coast) && s.glided().is_some_and(|x| x.altitude_m < 132_000.0),
            |c, v| sunlit(c, v, 52.0, 1.0, 0.25),
        ),
        with(
            "d13_entry_plasma",
            |s| {
                s.glided()
                    .is_some_and(|x| x.altitude_m < 76_000.0 && x.speed > 7_000.0)
            },
            |c, v| chase(c, v, 44.0, 0.5, -0.35),
        ),
        with(
            "d14_first_bank",
            |s| {
                s.down_since("first bank, right")
                    .or_else(|| s.down_since("first bank, left"))
                    .is_some_and(|t| t >= 25.0)
            },
            |c, v| chase(c, v, 62.0, 3.0, 0.2),
        ),
        with(
            "d15_over_central_america",
            |s| s.glided().is_some_and(|x| x.mach < 19.0),
            |c, v| chase(c, v, 130.0, 2.8, 0.55),
        ),
        with(
            "d16_roll_reversal_over_the_gulf",
            |s| s.glided().is_some_and(|x| x.mach < 9.0),
            |c, v| chase(c, v, 70.0, 2.2, 0.3),
        ),
        with(
            "d17_taem_over_florida",
            |s| s.down_since("TAEM interface").is_some_and(|t| t >= 25.0),
            |c, v| chase(c, v, 150.0, 3.0, 0.6),
        ),
        with(
            "d18_round_the_hac_over_the_cape",
            |s| {
                s.gliding(P::Taem)
                    && s.glide.is_some_and(|g| g.on_hac())
                    && s.glided().is_some_and(|x| x.height_m < 7_000.0)
            },
            |c, v| chase(c, v, 240.0, 2.6, 0.85),
        ),
        with(
            "d19_outer_glide_slope",
            |s| s.gliding(P::Approach) && s.glided().is_some_and(|x| x.height_m < 2_600.0),
            |c, v| chase(c, v, 65.0, 3.05, 0.12),
        ),
        // (Close in: from beside the runway she was a dot a few kilometres out.)
        with(
            "d20_preflare",
            |s| s.down_since("preflare").is_some_and(|t| t >= 3.0),
            |c, v| chase(c, v, 70.0, 2.2, 0.02),
        ),
        with(
            "d21_gear_down",
            |s| s.down_since("gear down").is_some_and(|t| t >= 2.0),
            |c, v| chase(c, v, 42.0, 1.9, -0.06),
        ),
        at(
            "d22_main_gear_touchdown",
            |s| {
                s.down_since("main gear touchdown")
                    .is_some_and(|t| t >= 0.5)
            },
            || by_the_runway(850.0, 95.0, 1.6),
        ),
        with(
            "d23_drag_chute",
            |s| s.down_since("drag chute out").is_some_and(|t| t >= 4.5),
            |c, v| chase(c, v, 80.0, 2.5, 0.12),
        ),
        with(
            "d24_nose_gear_down",
            |s| {
                s.down_since("nose gear touchdown")
                    .is_some_and(|t| t >= 2.0)
            },
            |c, v| chase(c, v, 58.0, 1.2, 0.07),
        ),
        ShuttleShot {
            name: "d25_wheel_stop",
            when: |s| s.down_since("wheel stop").is_some_and(|t| t >= 3.0),
            eye: Eye::Near(DVec3::new(45.0, 70.0, 1.7)),
        },
    ]
}

/// STS-133's film: Discovery from pad 39A to orbit, then landing day from the deorbit burn
/// to wheel stop on runway 15.
#[allow(clippy::too_many_arguments)]
fn run_shuttle(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    ups: Query<(Entity, &rocket_range::shuttle::ShuttleFlight)>,
    downs: Query<(
        Entity,
        &rocket_range::shuttle::ShuttleReturn,
        Option<&engine_vehicles::rocket::GlideGuidance>,
        Has<rocket_range::shuttle::OrbitStart>,
    )>,
    rockets: Query<(&Transform, &Rocket)>,
    all: Query<Entity, With<Rocket>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
) {
    use rocket_range::shuttle::{
        DownPhase, LANDING_DAY_LEAD_S, ShuttleFlight, UpPhase, launch_t, shuttle_ascent,
        shuttle_design, spawn_last_orbit, sts133, utc,
    };
    film.frames += 1;
    if film.frames > 2_000_000 {
        exit.write(AppExit::Success);
        return;
    }
    let list = shuttle_shots();
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    let up = ups.iter().next();
    let down = downs.iter().next();
    let want_down = film.shot >= SHUTTLE_DOWN_FROM;
    // The stack on the pad nine seconds before liftoff (a few frames in: the range's own
    // rocket, despawned on the first, still had its prompt to be fitted and the queued insert
    // panicked on the gone entity).
    if !want_down && up.is_none() && !film.windowed && film.frames >= 5 {
        film.windowed = true;
        for e in &all {
            commands.entity(e).despawn();
        }
        clock.seconds = launch_t() - 9.0;
        clock.warp = 1.0;
        commands.queue(|world: &mut World| {
            engine_space::travel_home(world, 0.05);
        });
        let s = engine_vehicles::rocket::spawn(
            &mut commands,
            &shuttle_design(),
            Transform::from_xyz(0.0, 0.05, 0.0),
        );
        commands.entity(s.body).insert((
            engine::world::SimulationFocus::default(),
            ShuttleFlight::default(),
        ));
        range.ship = Some(s.body);
        film.on_pad = 0;
        return;
    }
    // Landing day: the clock to five minutes before the burn, then Discovery on her last
    // orbit a few frames later (the spawn reads the Earth's turn from the space state).
    if want_down && down.is_none() {
        commands.insert_resource(RenderPaused);
        clock.warp = 1.0;
        let target = utc(sts133::DEORBIT_UTC) - LANDING_DAY_LEAD_S;
        if film.frames % 30 == 10 {
            clock.seconds = target;
        }
        if film.frames.is_multiple_of(30) && (clock.seconds - target).abs() < 5.0 {
            for e in &all {
                commands.entity(e).despawn();
            }
            range.ship = None;
            commands.queue(|world: &mut World| {
                if spawn_last_orbit(world).is_none() {
                    engine::core::log::info!("film: Discovery not on her last orbit yet");
                }
            });
        }
        return;
    }
    film.on_pad += 1;
    let ship = if want_down {
        down.map(|d| d.0)
    } else {
        up.map(|u| u.0)
    };
    if let Some(e) = ship.filter(|e| rockets.contains(*e)) {
        range.ship = Some(e);
    }
    // The ascent's guidance from main engine start (T−6.6 s).
    if let Some((e, _)) = up
        && !film.launched
        && clock.seconds >= launch_t() - 6.6
    {
        film.launched = true;
        commands.entity(e).insert(shuttle_ascent());
    }
    let seen = ShuttleSeen {
        up: up.map(|u| u.1),
        down: down.map(|d| d.1),
        glide: down.and_then(|d| d.2),
        clock: clock.seconds,
        frames: film.on_pad,
    };
    if up.is_some_and(|u| u.1.phase == UpPhase::Failed)
        || down.is_some_and(|d| d.1.phase == DownPhase::Failed)
    {
        engine::core::log::warn!("film: STS-133 failed at {}", shot.name);
        exit.write(AppExit::Success);
        return;
    }
    if film.frames.is_multiple_of(20_000) {
        engine::core::log::info!(
            "film: STS-133 shot {} at {}",
            shot.name,
            rocket_range::shuttle::utc_text(clock.seconds)
        );
    }
    let due = (shot.when)(&seen);
    time.set_source(TimeSource::Manual {
        step_secs: if due { SETTLE_S } else { 1.0 / 60.0 },
    });
    if !due {
        commands.insert_resource(RenderPaused);
        // Coasts on rails at ten times: up to apogee before OMS-2, round the last orbit to
        // the burn, and from the burn down to the top of the air.
        let r = ship.and_then(|e| rockets.get(e).ok()).map(|(_, r)| r);
        let quiet = r.is_some_and(|r| r.telemetry.thrust_n == 0.0);
        let high = r.is_some_and(|r| r.telemetry.altitude_m > 140_000.0);
        let coast_up = up.is_some_and(|u| u.1.phase == UpPhase::ToApogee && u.1.t_phase > 30.0);
        let coast_down = down.is_some_and(|d| match d.1.phase {
            // Not before she is set moving on her orbit: the rails would take her still
            // body's zero speed, and she fell straight down from 350 km.
            DownPhase::Wait => !d.3 && clock.seconds < utc(sts133::DEORBIT_UTC) - 40.0,
            DownPhase::Glide => d.2.is_some_and(|g| g.elapsed_s > 60.0),
            _ => false,
        });
        clock.warp = if quiet && high && (coast_up || coast_down) {
            10.0
        } else {
            1.0
        };
        return;
    }
    commands.remove_resource::<RenderPaused>();
    clock.warp = 1.0;
    if film.waited == 0 {
        for mut c in &mut cams {
            match &shot.eye {
                Eye::With(view_fn) => view_fn(&mut c, &mut view),
                Eye::At(spot) => {
                    chase(&mut c, &mut view, 60.0, 0.0, 0.0);
                    view.fixed_at = Some(spot());
                }
                Eye::Near(off) => {
                    chase(&mut c, &mut view, 60.0, 0.0, 0.0);
                    if let Some((tf, _)) = range.ship.and_then(|s| rockets.get(s).ok()) {
                        let strip = rocket_range::cape::strip();
                        let (along, across) = strip.local(tf.translation.x, tf.translation.z);
                        view.fixed_at = Some(strip.point(along + off.x, across + off.y, off.z));
                    }
                }
            }
        }
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.backdrop = None;
        view.backdrop_ship = None;
        view.fixed_at = None;
        view.pair = None;
    }
}

// ---------------------------------------------------------------- Artemis I

/// What a picture of Artemis I is taken on: the climb's guidance, then the mission.
struct ArtemisSeen<'a> {
    g: Option<&'a AscentGuidance>,
    m: Option<&'a MoonMission>,
    /// Space clock, and mission elapsed time (from the liftoff flown).
    t: f64,
    met: f64,
    frames: u64,
}

impl ArtemisSeen<'_> {
    fn since(&self, what: &str) -> Option<f64> {
        let g = self.g?;
        g.event(what).map(|e| g.elapsed_s - e.sample.t)
    }

    fn noted(&self, what: &str) -> Option<f64> {
        self.m?.since_note(what, self.t)
    }

    fn cut(&self, name: &str) -> Option<f64> {
        self.m.and_then(|m| cut(m, name)).map(|c| self.t - c)
    }

    fn burning(&self, name: &str, s: f64) -> bool {
        self.m.is_some_and(|m| burning_for(m, name, self.t, s))
    }

    fn entry(&self) -> Option<rocket_range::entry::EntrySample> {
        self.m.and_then(|m| m.entry_now)
    }
}

/// Where a picture of Artemis I is taken from.
enum ArtemisEye {
    /// Going with the ship.
    With(fn(&mut RangeCamera, &mut ViewState)),
    /// Standing on the ground by the pad at a fixed spot (world, the pad's frame): on the
    /// land side, between two of the lightning towers.
    At(DVec3),
}

struct ArtemisShot {
    name: &'static str,
    when: fn(&ArtemisSeen) -> bool,
    eye: ArtemisEye,
}

fn artemis_shots() -> Vec<ArtemisShot> {
    let with = |name, when, view| ArtemisShot {
        name,
        when,
        eye: ArtemisEye::With(view),
    };
    let ground = |name, when, x: f64, y: f64, z: f64| ArtemisShot {
        name,
        when,
        eye: ArtemisEye::At(DVec3::new(x, y, z)),
    };
    vec![
        // 16 November 2022, the climb from pad 39B.
        ground(
            "x01_sls_on_pad_39b",
            |s| s.frames > 40 && s.met >= -8.4,
            -250.0,
            30.0,
            67.0,
        ),
        ground(
            "x02_core_stage_engine_start",
            |s| s.met >= -2.5,
            -183.0,
            8.0,
            49.0,
        ),
        ground("x03_liftoff", |s| s.met >= 4.0, -260.0, 6.0, 70.0),
        ground(
            "x04_clearing_the_tower",
            |s| s.met >= 11.0,
            -1_236.0,
            25.0,
            330.0,
        ),
        with(
            "x05_max_q",
            |s| s.met >= 72.0,
            |c, v| chase(c, v, 230.0, 2.3, 0.08),
        ),
        with(
            "x06_booster_separation",
            |s| s.met >= 127.5,
            |c, v| chase(c, v, 260.0, 1.9, 0.22),
        ),
        with(
            "x07_abort_tower_jettison",
            |s| s.since("stage 4").is_some_and(|t| t >= 0.6),
            |c, v| chase(c, v, 150.0, 2.2, 0.12),
        ),
        with(
            "x08_core_stage_cut_off",
            // The climb's guidance goes at the cut-off, the frame the mission takes over.
            |s| {
                s.g.is_some_and(|g| g.phase == AscentPhase::Orbit)
                    || s.noted("core stage away").is_some()
            },
            |c, v| sunlit(c, v, 150.0, 2.4, 0.2),
        ),
        with(
            "x09_core_stage_separation",
            |s| s.noted("core stage away").is_some_and(|t| t >= 30.0),
            |c, v| chase(c, v, 110.0, 1.5, 0.3),
        ),
        with(
            "x10_solar_wings_open",
            |s| s.noted("core stage away").is_some_and(|t| t >= 60.0),
            |c, v| sunlit(c, v, 32.0, 2.6, 0.2),
        ),
        with(
            "x11_perigee_raise",
            |s| s.burning("PRM", 12.0),
            |c, v| chase(c, v, 45.0, 2.5, 0.15),
        ),
        with(
            "x12_tli_burn",
            |s| s.burning("TLI", 240.0),
            |c, v| chase(c, v, 48.0, 2.7, 0.18),
        ),
        with(
            "x13_tli_over_the_earth",
            |s| s.burning("TLI", 800.0),
            |c, v| chase(c, v, 55.0, 1.3, 0.06),
        ),
        with(
            "x14_orion_separation",
            |s| s.noted("Orion away").is_some_and(|t| t >= 25.0),
            |c, v| sunlit(c, v, 30.0, 2.2, 0.25),
        ),
        with(
            "x15_leaving_earth",
            |s| s.cut("TLI").is_some_and(|t| t >= 6.0 * 3600.0),
            |c, v| behind(c, v, "Earth", 30.0, 0.25, 0.12),
        ),
        with(
            "x16_map_out",
            |s| s.cut("TLI").is_some_and(|t| t >= 1.5 * 86_400.0),
            |c, v| {
                chase(c, v, 45.0, 0.3, 1.1);
                v.map = true;
                c.map_distance_radii = 60.0;
            },
        ),
        with(
            "x17_moon_ahead",
            |s| {
                s.m.is_some_and(|m| {
                    m.phase == MoonPhase::ToMoon
                        && m.burns.iter().all(|b| b.name != "OPF")
                        && m.planned_pass.is_some_and(|p| s.t > p.t - 1_500.0)
                })
            },
            // The Moon was two days from new: coming in from Earth's side Orion saw its night
            // side, the Sun behind it, and the far side's sunlit edge growing as it came round.
            |c, v| behind(c, v, "Moon", 28.0, 0.3, 0.1),
        ),
        with(
            "x18_outbound_flyby_burn",
            |s| s.burning("OPF", 60.0),
            |c, v| chase(c, v, 30.0, 2.4, 0.2),
        ),
        with(
            "x19_earth_beyond_the_moon",
            |s| s.cut("OPF").is_some_and(|t| t >= 1_200.0),
            |c, v| behind(c, v, "Earth", 26.0, 0.18, 0.06),
        ),
        with(
            "x20_map_flyby",
            |s| s.cut("OPF").is_some_and(|t| t >= 6.0 * 3600.0),
            |c, v| {
                chase(c, v, 45.0, 0.3, 1.0);
                v.map = true;
                c.map_distance_radii = 50.0;
            },
        ),
        with(
            "x21_dro_insertion",
            |s| s.burning("DRI", 30.0),
            |c, v| sunlit(c, v, 30.0, 2.3, 0.2),
        ),
        with(
            "x22_moon_and_earth_from_the_dro",
            |s| s.cut("DRI").is_some_and(|t| t >= 2.0 * 86_400.0),
            |c, v| behind(c, v, "Moon", 24.0, 0.15, 0.05),
        ),
        with(
            "x23_farthest_from_earth",
            |s| s.cut("DRI").is_some_and(|t| t >= 3.0 * 86_400.0),
            |c, v| behind(c, v, "Earth", 26.0, 0.2, 0.06),
        ),
        with(
            "x24_map_dro",
            |s| s.cut("DRI").is_some_and(|t| t >= 3.1 * 86_400.0),
            |c, v| {
                chase(c, v, 45.0, 0.3, 1.0);
                v.map = true;
                c.map_distance_radii = 40.0;
            },
        ),
        with(
            "x25_dro_departure",
            |s| s.burning("DRD", 20.0),
            |c, v| chase(c, v, 30.0, 2.5, 0.2),
        ),
        with(
            "x26_return_flyby_burn",
            |s| s.burning("RPF", 90.0),
            |c, v| behind(c, v, "Moon", 26.0, 0.3, -0.05),
        ),
        with(
            "x27_moon_behind",
            |s| s.cut("RPF").is_some_and(|t| t >= 4.0 * 3600.0),
            |c, v| behind(c, v, "Moon", 28.0, 0.25, 0.1),
        ),
        with(
            "x28_map_home",
            |s| s.cut("RPF").is_some_and(|t| t >= 1.5 * 86_400.0),
            |c, v| {
                chase(c, v, 45.0, 0.3, 1.1);
                v.map = true;
                c.map_distance_radii = 90.0;
            },
        ),
        with(
            "x29_crew_module_separation",
            |s| s.noted("crew module away").is_some_and(|t| t >= 15.0),
            |c, v| behind(c, v, "Earth", 25.0, 0.3, 0.1),
        ),
        with(
            "x30_entry_interface",
            |s| s.m.is_some_and(|m| m.phase == MoonPhase::Entry),
            |c, v| chase(c, v, 30.0, 2.0, 0.15),
        ),
        with(
            "x31_first_dip",
            |s| s.entry().is_some_and(|e| e.g > 2.5),
            |c, v| chase(c, v, 40.0, 2.4, 0.12),
        ),
        with(
            "x32_skip_top",
            |s| {
                s.entry()
                    .is_some_and(|e| e.t > 150.0 && e.altitude_m > 78_000.0)
            },
            |c, v| sunlit(c, v, 30.0, 2.0, 0.2),
        ),
        with(
            "x33_final_entry",
            |s| s.entry().is_some_and(|e| e.t > 400.0 && e.g > 2.0),
            |c, v| chase(c, v, 40.0, 0.6, 0.25),
        ),
        with(
            "x34_drogues",
            |s| {
                s.m.is_some_and(|m| m.chutes_open)
                    && s.entry()
                        .is_some_and(|e| (3_500.0..6_000.0).contains(&e.altitude_m))
            },
            |c, v| night_lit(c, v, 40.0, 2.0, -0.1),
        ),
        with(
            "x35_main_parachutes",
            |s| {
                s.m.is_some_and(|m| m.chutes_open)
                    && s.entry().is_some_and(|e| e.altitude_m < 1_500.0)
            },
            |c, v| night_lit(c, v, 110.0, 2.2, -0.12),
        ),
        with(
            "x36_splashdown",
            |s| {
                s.m.is_some_and(|m| {
                    m.phase == MoonPhase::Arrived
                        && m.entry
                            .zip(m.landing)
                            .is_some_and(|(e, l)| s.t > e.t + l.t + 1.0)
                })
            },
            |c, v| night_lit(c, v, 45.0, 1.0, 0.18),
        ),
    ]
}

/// Chasing the ship by night (Orion came down on the night side here, where the real one came
/// down in a Pacific morning): a lamp beside the camera lights it, as a night film is lit,
/// about a full moon's light a hundred times over.
fn night_lit(c: &mut RangeCamera, v: &mut ViewState, distance: f64, yaw: f64, pitch: f64) {
    chase(c, v, distance, yaw, pitch);
    let lux = 30.0;
    v.fill_lm = Some((lux * 4.0 * std::f64::consts::PI * distance * distance) as f32);
}

/// Artemis I's film: SLS from pad 39B to the first orbit, the translunar injection, the
/// flybys and the distant retrograde orbit, home through the skip entry to the Pacific.
#[allow(clippy::too_many_arguments)]
fn run_artemis(
    mut film: ResMut<Film>,
    mut range: ResMut<crate::Range>,
    mut commands: Commands,
    mut view: ResMut<ViewState>,
    mut cams: Query<&mut RangeCamera>,
    missions: Query<&MoonMission>,
    guidance: Query<&AscentGuidance>,
    all: Query<Entity, With<Rocket>>,
    mut clock: ResMut<SpaceClock>,
    mut shots: ResMut<Screenshots>,
    mut exit: MessageWriter<AppExit>,
    mut time: ResMut<Time>,
) {
    use rocket_range::artemis::{launch_t, sls_ascent, sls_design};
    film.frames += 1;
    if film.frames > 3_000_000 {
        exit.write(AppExit::Success);
        return;
    }
    let list = artemis_shots();
    let Some(shot) = list.get(film.shot) else {
        exit.write(AppExit::Success);
        return;
    };
    // The stack on the pad nine seconds before liftoff.
    if !film.windowed && film.frames >= 5 {
        film.windowed = true;
        for e in &all {
            commands.entity(e).despawn();
        }
        clock.seconds = launch_t() - 9.0;
        clock.warp = 1.0;
        commands.queue(|world: &mut World| {
            engine_space::travel_home(world, 0.05);
        });
        let s = engine_vehicles::rocket::spawn(
            &mut commands,
            &sls_design(),
            Transform::from_xyz(0.0, 0.05, 0.0),
        );
        commands.entity(s.body).insert((
            engine::world::SimulationFocus::default(),
            MoonAfterOrbit { artemis: true },
        ));
        range.ship = Some(s.body);
        film.on_pad = 0;
        return;
    }
    let Some(ship) = range.ship else {
        return;
    };
    film.on_pad += 1;
    // The core stage's engines from T−6.4 s, and the climb.
    if !film.launched && clock.seconds >= launch_t() - 6.4 {
        film.launched = true;
        commands.entity(ship).insert(sls_ascent());
    }
    let g = guidance.get(ship).ok();
    let m = missions.get(ship).ok();
    if g.is_some_and(|g| g.phase == AscentPhase::Failed)
        || m.is_some_and(|m| m.phase == MoonPhase::Failed)
    {
        engine::core::log::warn!("film: Artemis I failed at {}", shot.name);
        exit.write(AppExit::Success);
        return;
    }
    let seen = ArtemisSeen {
        g,
        m,
        t: clock.seconds,
        met: clock.seconds - launch_t(),
        frames: film.on_pad,
    };
    if film.frames.is_multiple_of(20_000) {
        engine::core::log::info!(
            "film: Artemis I shot {} at {}",
            shot.name,
            rocket_range::shuttle::utc_text(clock.seconds)
        );
    }
    let due = (shot.when)(&seen);
    time.set_source(TimeSource::Manual {
        step_secs: if due { SETTLE_S } else { 1.0 / 60.0 },
    });
    if !due {
        commands.insert_resource(RenderPaused);
        return;
    }
    commands.remove_resource::<RenderPaused>();
    clock.warp = 1.0;
    if film.waited == 0 {
        for mut c in &mut cams {
            match shot.eye {
                ArtemisEye::With(view_fn) => view_fn(&mut c, &mut view),
                ArtemisEye::At(at) => {
                    chase(&mut c, &mut view, 60.0, 0.0, 0.0);
                    view.fixed_at = Some(at);
                }
            }
        }
    }
    film.waited += 1;
    if film.waited == MOON_SETTLE_FRAMES {
        shots.request(format!("{}/{}.png", film.dir, shot.name));
    }
    if film.waited >= MOON_SETTLE_FRAMES + 2 {
        film.waited = 0;
        film.shot += 1;
        view.map = false;
        view.backdrop = None;
        view.backdrop_ship = None;
        view.fixed_at = None;
        view.pair = None;
    }
}
