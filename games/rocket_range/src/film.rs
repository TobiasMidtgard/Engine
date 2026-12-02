//! `--film <dir>`: the heavy rocket flies itself to orbit while the camera takes pictures of
//! each moment that matters (the pad, liftoff, the climb, staging, high over Earth, orbit,
//! the map), then the app quits. Time runs in fixed steps so the flight is the same on any
//! machine, rendered or not.
//!
//! `--film-moon <dir>`: the same rocket launched in the day's window to the Moon, flown there
//! and home by [`MoonMission`], with pictures of each burn, the coast out and back (Earth and
//! then the Moon behind the ship), the map, and lunar orbit.

use engine::core::time::TimeSource;
use engine::prelude::*;
use engine::render::RenderPaused;
use engine_space::SpaceClock;
use engine_vehicles::rocket::{AscentGuidance, AscentPhase};
use rocket_range::mission::{MoonAfterOrbit, MoonMission, MoonPhase, TripBodies, moon_window};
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
        let i = args
            .iter()
            .position(|a| a == "--film" || a == "--film-moon")?;
        Some(Film {
            moon,
            windowed: false,
            dir: args
                .get(i + 1)
                .cloned()
                .unwrap_or_else(|| "screenshots/rocket_range".into()),
            shot: 0,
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
        if self.moon {
            app.insert_resource(self)
                .add_systems(Update, run_moon.after(rocket_range::mission::warp));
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
    c.distance = distance;
    c.yaw = yaw;
    c.pitch = pitch;
}

fn behind(c: &mut RangeCamera, v: &mut ViewState, body: &str, distance: f64, yaw: f64, pitch: f64) {
    chase(c, v, distance, yaw, pitch);
    v.backdrop = Some(body.into());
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
        let design = range.design().clone();
        let ship = crate::spawn_ship(&mut commands, &design);
        commands.entity(ship).insert((
            AscentGuidance {
                handover_gamma_deg: 19.1,
                max_accel_g: 4.0,
                ..AscentGuidance::circular(range.target_m, range.azimuth_deg)
            },
            MoonAfterOrbit,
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
