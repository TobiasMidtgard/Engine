//! `--film <dir>`: the heavy rocket flies itself to orbit while the camera takes pictures of
//! each moment that matters (the pad, liftoff, the climb, staging, high over Earth, orbit,
//! the map), then the app quits. Time runs in fixed steps so the flight is the same on any
//! machine, rendered or not.

use engine::core::time::TimeSource;
use engine::prelude::*;
use engine_vehicles::rocket::{AscentGuidance, AscentPhase};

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

impl Film {
    pub fn from_args() -> Option<Film> {
        let args: Vec<String> = std::env::args().collect();
        let i = args.iter().position(|a| a == "--film")?;
        Some(Film {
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
        app.insert_resource(self).add_systems(Update, run);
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
