//! The audio module inside a running app: ground contacts become footsteps you can hear,
//! thin air goes quiet, and the footstep trail walks every surface.

use std::collections::BTreeSet;

use engine_audio::{Audio, AudioCue, AudioListener, AudioOutput, AudioPlugin, AudioSettings};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::{ContactKind, GroundContact, SurfaceMaterials};

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / 30.0,
        });
    app.insert_resource(AudioSettings {
        output: AudioOutput::Offline,
        // Birds and insects would add voices to every test; the nature test turns them on.
        nature: false,
        // Wind in the grass and trees likewise; the woods test turns it on.
        woods: false,
        ..Default::default()
    });
    app.add_plugins(AudioPlugin);
    app
}

fn step_on(app: &mut App, surface: &str, at: DVec3) {
    let id = app.world.resource::<SurfaceMaterials>().id(surface);
    app.world.write_message(GroundContact {
        position: at,
        normal: Vec3::Y,
        size: [0.1, 0.27],
        yaw: 0.0,
        load_kg: 75.0,
        speed: 1.4,
        kind: ContactKind::Foot,
        surface: id,
        entity: None,
    });
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

fn record(
    app: &mut App,
    name: &str,
    frames: usize,
    mut each: impl FnMut(&mut App, usize),
) -> Vec<f32> {
    let path = std::env::temp_dir().join(format!("engine_audio_{name}_{}.wav", std::process::id()));
    app.update();
    app.world
        .resource_mut::<Audio>()
        .start_recording(&path, 60.0)
        .expect("record");
    for i in 0..frames {
        each(app, i);
        app.update();
    }
    let (path, _) = app
        .world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop");
    let wav = engine_audio::wav::read_wav(&path).expect("read back");
    let _ = std::fs::remove_file(&path);
    wav.samples
}

#[test]
fn footsteps_from_ground_contacts_are_heard() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let samples = record(&mut app, "steps", 45, |app, i| {
        if i % 15 == 0 {
            step_on(app, "mud", DVec3::new(0.3, 0.0, -0.5));
        }
    });
    let audio = app.world.resource::<Audio>();
    assert!(
        audio.is_offline(),
        "headless runs render offline: {}",
        audio.status()
    );
    let level = rms(&samples);
    assert!(
        level > 0.003,
        "three muddy steps should be audible, rms {level}"
    );
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(peak < 1.0, "the limiter keeps it under full scale: {peak}");

    // Silence once they're over.
    let quiet = record(&mut app, "after", 30, |_, _| {});
    assert!(
        rms(&quiet) < level * 0.2,
        "steps end: {} vs {level}",
        rms(&quiet)
    );
}

#[test]
fn a_footstep_without_a_speed_goes_at_its_walkers_pace() {
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update_n(3);
    let grass = app.world.resource::<SurfaceMaterials>().id("grass");
    let loudness = |app: &mut App, entity: Entity| {
        app.world.write_message(GroundContact {
            position: DVec3::new(0.5, 0.0, -1.0),
            normal: Vec3::Y,
            size: [0.1, 0.27],
            yaw: 0.0,
            load_kg: 75.0,
            speed: 0.0,
            kind: ContactKind::Foot,
            surface: grass,
            entity: Some(entity),
        });
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        msgs.iter_current_update_messages()
            .filter(|c| c.name.starts_with("footstep"))
            .map(|c| c.loudness)
            .next()
            .expect("the step plays")
    };
    // An animation clip's footstep carries no speed; the runner's animation says 4 m/s.
    let mut params = AnimationParams::default();
    params.set("speed", 4.0);
    let runner = app.world.spawn(params).id();
    let standing = app.world.spawn_empty().id();
    let ran = loudness(&mut app, runner);
    let stood = loudness(&mut app, standing);
    assert!(ran > stood * 2.0, "running {ran} vs standing {stood}");
}

#[test]
fn footsteps_out_of_earshot_are_skipped() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update_n(3);
    // (The wind may already be blowing.)
    let before = app.world.resource::<Audio>().voice_count();
    step_on(&mut app, "gravel", DVec3::new(500.0, 0.0, 0.0));
    app.update();
    assert_eq!(app.world.resource::<Audio>().voice_count(), before);
    step_on(&mut app, "gravel", DVec3::new(5.0, 0.0, 0.0));
    app.update();
    assert_eq!(app.world.resource::<Audio>().voice_count(), before + 1);
}

#[test]
fn there_is_no_sound_in_space() {
    let mut app = app();
    // 120 km up: no air to carry the sound of your own boots on the hull.
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 120_000.0, 0.0),
    ));
    let samples = record(&mut app, "space", 30, |app, i| {
        if i % 10 == 0 {
            step_on(app, "metal", DVec3::new(0.2, 119_998.3, 0.0));
        }
    });
    assert!(
        rms(&samples) < 1e-4,
        "space should be silent: {}",
        rms(&samples)
    );
}

#[test]
fn the_trail_walks_every_surface() {
    let mut app = app();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: 0.1 });
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 20.0, 0.0),
    ));
    app.add_systems(Startup, |mut commands: Commands| {
        engine_audio::demo::spawn_demo(&mut commands, DVec3::ZERO);
    });
    #[derive(Resource, Default)]
    struct Heard(BTreeSet<String>);
    app.init_resource::<Heard>().add_systems(
        Last,
        |mut cues: MessageReader<AudioCue>, mut heard: ResMut<Heard>| {
            for c in cues.read() {
                heard.0.insert(c.name.clone());
            }
        },
    );
    // The runner goes round the 116 m loop in under 30 s.
    app.update_n(320);
    let heard = &app.world.resource::<Heard>().0;
    for surface in engine_audio::demo::STRETCHES.iter().map(|s| s.0) {
        let name = format!("footstep.{surface}");
        assert!(heard.contains(&name), "never heard {name}; heard {heard:?}");
    }
}

#[test]
fn trail_people_ask_for_bodies_and_step_aside_for_them() {
    use engine_world::animation::{BodyRequest, SkeletonPose};
    let mut app = app();
    app.add_systems(Startup, |mut commands: Commands| {
        engine_audio::demo::spawn_demo(&mut commands, DVec3::ZERO);
    });
    #[derive(Resource, Default)]
    struct Steps(Vec<Entity>);
    app.init_resource::<Steps>().add_systems(
        Last,
        |mut contacts: MessageReader<GroundContact>, mut steps: ResMut<Steps>| {
            steps.0.extend(contacts.read().filter_map(|c| c.entity));
        },
    );
    app.update();
    let mut named = |name: &str| {
        app.world
            .query::<(Entity, &Name)>()
            .iter(&app.world)
            .find(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e)
            .unwrap_or_else(|| panic!("no {name}"))
    };
    let (hiker, runner, horse, dog) = (
        named("Trail hiker"),
        named("Trail runner"),
        named("Trail horse"),
        named("Trail dog"),
    );
    for e in [hiker, runner] {
        let body = app
            .world
            .get::<BodyRequest>(e)
            .expect("a person asks for a body");
        assert_eq!(body.kind, "human");
        assert!(body.model.is_some());
    }
    for (e, kind) in [(horse, "horse"), (dog, "dog")] {
        let body = app
            .world
            .get::<BodyRequest>(e)
            .expect("an animal asks for a body");
        assert_eq!(body.kind, kind);
        assert!(body.height.is_some_and(|h| h > 0.3));
    }

    // Until a body arrives the stand-ins walk and step.
    app.update_n(60);
    let steps = std::mem::take(&mut app.world.resource_mut::<Steps>().0);
    assert!(steps.contains(&hiker) && steps.contains(&horse));

    // (Headless, the stand-in's parts have no renderer; give them one to see them hide.)
    let parts: Vec<Entity> = app.world.get::<Children>(hiker).unwrap().to_vec();
    assert!(!parts.is_empty());
    for &p in &parts {
        app.world
            .entity_mut(p)
            .insert(engine_render::MeshRenderer::default());
    }
    let shown = |app: &App| {
        parts
            .iter()
            .filter(|&&p| {
                app.world
                    .get::<engine_render::MeshRenderer>(p)
                    .unwrap()
                    .visible
            })
            .count()
    };

    // The animation module answers for the hiker: its body shows and its own feet step.
    app.world.entity_mut(hiker).insert(SkeletonPose::default());
    app.update_n(60);
    let steps = std::mem::take(&mut app.world.resource_mut::<Steps>().0);
    assert!(!steps.contains(&hiker), "the hiker stepped twice");
    assert!(steps.contains(&horse));
    assert_eq!(shown(&app), 0, "the stand-in still shows");

    // The body goes again: the stand-in is back.
    app.world.entity_mut(hiker).remove::<SkeletonPose>();
    app.update_n(60);
    assert!(app.world.resource::<Steps>().0.contains(&hiker));
    assert_eq!(shown(&app), parts.len());
}

/// A concrete wall: the plane x = 5, as tall and wide as you like.
struct Wall;

impl engine_world::physics::PhysicsQuery for Wall {
    fn raycast(
        &self,
        origin: DVec3,
        dir: Vec3,
        max_distance: f32,
        _: &engine_world::physics::QueryFilter,
    ) -> Option<engine_world::physics::Hit> {
        if dir.x.abs() < 1e-6 {
            return None;
        }
        let t = ((5.0 - origin.x) / dir.x as f64) as f32;
        (t > 0.0 && t <= max_distance).then(|| engine_world::physics::Hit {
            entity: Entity::PLACEHOLDER,
            point: origin + (dir * t).as_dvec3(),
            normal: Vec3::NEG_X,
            distance: t,
            surface: engine_world::SurfaceId(12),
        })
    }
    fn shapecast(
        &self,
        _: &engine_world::physics::ColliderShape,
        _: DVec3,
        _: Quat,
        _: Vec3,
        _: f32,
        _: &engine_world::physics::QueryFilter,
    ) -> Option<engine_world::physics::Hit> {
        None
    }
    fn overlap(
        &self,
        _: &engine_world::physics::ColliderShape,
        _: DVec3,
        _: Quat,
        _: &engine_world::physics::QueryFilter,
        _: &mut Vec<Entity>,
    ) {
    }
    fn closest_point(
        &self,
        _: DVec3,
        _: f32,
        _: &engine_world::physics::QueryFilter,
    ) -> Option<engine_world::physics::Hit> {
        None
    }
}

/// Energy above 2 kHz relative to the whole (how bright a recording is).
fn brightness(samples: &[f32]) -> f32 {
    let mono: Vec<f32> = samples.chunks(2).map(|c| 0.5 * (c[0] + c[1])).collect();
    // First difference ≈ a high-pass: its share of the energy tracks the highs.
    let diff: f32 = mono.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
    let all: f32 = mono.iter().map(|x| x * x).sum();
    diff / all.max(1e-12)
}

#[test]
fn walls_muffle_sounds_behind_them() {
    let mut app = app();
    app.insert_resource(engine_world::physics::PhysicsQueries(std::sync::Arc::new(
        Wall,
    )));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    // Gravel steps 10 m away: first in the open (-x), then behind the wall (+x).
    let open = record(&mut app, "open", 60, |app, i| {
        if i % 15 == 0 {
            step_on(app, "gravel", DVec3::new(-10.0, 0.0, 0.0));
        }
    });
    let walled = record(&mut app, "walled", 60, |app, i| {
        if i % 15 == 0 {
            step_on(app, "gravel", DVec3::new(10.0, 0.0, 0.0));
        }
    });
    let (lo, lw) = (rms(&open), rms(&walled));
    assert!(
        lw < lo * 0.45,
        "the wall should quieten the steps: {lw} vs {lo}"
    );
    let (bo, bw) = (brightness(&open), brightness(&walled));
    assert!(bw < bo * 0.6, "and muffle them: {bw} vs {bo}");

    // Without occlusion the wall changes nothing.
    app.world.resource_mut::<AudioSettings>().occlusion = false;
    let off = record(&mut app, "off", 60, |app, i| {
        if i % 15 == 0 {
            step_on(app, "gravel", DVec3::new(10.0, 0.0, 0.0));
        }
    });
    assert!(rms(&off) > lo * 0.6, "{} vs {lo}", rms(&off));
}

fn heat_disc(app: &mut App, center: DVec3, radius: f64, celsius: f32) {
    let mut heat = app.world.resource_mut::<engine_world::HeatField>();
    let grid = &mut heat.grid;
    let lo = grid.cell_at(center - DVec3::splat(radius));
    let hi = grid.cell_at(center + DVec3::splat(radius));
    for y in lo.y..=hi.y {
        for x in lo.x..=hi.x {
            let c = IVec2::new(x, y);
            let cc = grid.cell_center(c);
            if DVec2::new(cc.x - center.x, cc.y - center.z).length() <= radius {
                grid.set(c, celsius);
            }
        }
    }
}

#[test]
fn burning_ground_and_burning_things_are_heard() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let quiet = record(&mut app, "no_fire", 45, |_, _| {});

    // A patch of grass burning 8 m away.
    heat_disc(&mut app, DVec3::new(8.0, 0.0, 0.0), 3.0, 700.0);
    let mut cues = Vec::new();
    let burning = record(&mut app, "grass_fire", 60, |app, _| {
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(
            msgs.iter_current_update_messages()
                .filter(|c| c.name == "fire")
                .filter_map(|c| c.position),
        );
    });
    let quiet_rms = rms(&quiet[quiet.len() / 2..]);
    let fire_rms = rms(&burning[burning.len() / 2..]);
    assert!(
        fire_rms > quiet_rms * 2.0 && fire_rms > 0.01,
        "fire {fire_rms} vs quiet {quiet_rms}"
    );
    assert_eq!(cues.len(), 1, "one patch, one fire: {cues:?}");
    assert!(
        cues[0].distance(DVec3::new(8.0, 0.6, 0.0)) < 1.5,
        "{}",
        cues[0]
    );

    // A burning tree is heard on its own; when the ground goes out its fire fades.
    app.world.spawn((
        Transform::from_xyz(-12.0, 0.0, 0.0),
        engine_world::Combustible {
            fuel_kg: 60.0,
            state: engine_world::BurnState::Burning,
            ..Default::default()
        },
    ));
    heat_disc(&mut app, DVec3::new(8.0, 0.0, 0.0), 3.0, 0.0);
    let before = app.world.resource::<Audio>().voice_count();
    let mut tree_cue = false;
    record(&mut app, "tree_fire", 120, |app, _| {
        let msgs = app.world.resource::<Messages<AudioCue>>();
        tree_cue |= msgs
            .iter_current_update_messages()
            .any(|c| c.name == "fire" && c.position.is_some_and(|p| p.x < -10.0));
    });
    assert!(tree_cue, "the burning tree was never heard");
    assert_eq!(
        app.world.resource::<Audio>().voice_count(),
        before,
        "the grass fire should have faded out as the tree fire started"
    );
}

/// A lake east of x = 6 (its bed sloping down), and a brook running north along x = -9.
struct Lakeside;

impl engine_world::GroundQuery for Lakeside {
    fn sample(&self, p: DVec3) -> Option<engine_world::GroundSample> {
        let height = if p.x > 6.0 {
            -(p.x - 6.0) * 0.3
        } else if (p.x + 9.0).abs() < 1.0 {
            -0.4
        } else {
            0.0
        };
        Some(engine_world::GroundSample {
            height,
            normal: Vec3::Y,
            surface: Default::default(),
        })
    }
}

impl engine_world::WaterQuery for Lakeside {
    fn sample(&self, p: DVec3) -> Option<engine_world::WaterSample> {
        let (depth, velocity) = if p.x > 6.0 {
            ((p.x - 6.0) as f32 * 0.3, Vec3::ZERO)
        } else if (p.x + 9.0).abs() < 1.0 {
            (0.3, Vec3::new(0.0, 0.0, -1.2))
        } else {
            return None;
        };
        Some(engine_world::WaterSample {
            surface_height: if p.x > 6.0 { 0.0 } else { -0.1 },
            depth,
            velocity,
            normal: Vec3::Y,
        })
    }
}

#[test]
fn shores_lap_and_brooks_babble() {
    let mut app = app();
    app.insert_resource(engine_world::Ground(std::sync::Arc::new(Lakeside)));
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Lakeside)));
    let listener = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let by_water = record(&mut app, "lakeside", 150, |_, _| {});
    // Count only the water: compare with the same place with water sounds off.
    app.world.resource_mut::<AudioSettings>().water = false;
    let dry = record(&mut app, "lakeside_off", 150, |_, _| {});
    let (wet, quiet) = (
        rms(&by_water[by_water.len() / 2..]),
        rms(&dry[dry.len() / 2..]),
    );
    assert!(
        wet > quiet * 1.5 && wet > 0.002,
        "by the water {wet}, off {quiet}"
    );

    // Far inland there's nothing to hear.
    app.world.resource_mut::<AudioSettings>().water = true;
    app.world
        .entity_mut(listener)
        .insert(Transform::from_xyz(-200.0, 1.7, 0.0));
    record(&mut app, "inland_settle", 90, |_, _| {});
    let before = app.world.resource::<Audio>().voice_count();
    app.world.resource_mut::<AudioSettings>().water = false;
    record(&mut app, "inland_off", 90, |_, _| {});
    assert_eq!(app.world.resource::<Audio>().voice_count(), before);
}

#[test]
fn sounds_stay_put_when_the_world_shifts() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update();
    {
        let mut audio = app.world.resource_mut::<Audio>();
        let fs = audio.sample_rate();
        audio.play(
            engine_audio::effects::ToneSound::new(fs, 330.0, 4.0, 0.3),
            engine_audio::PlayOptions::at(DVec3::new(5.0, 1.7, 0.0)),
        );
    }
    let x = record(&mut app, "shift", 90, |app, i| {
        if i == 45 {
            // A floating-origin move: everything is now 10 km further along x.
            app.world
                .write_message(engine_world::WorldShift::translate(DVec3::new(
                    10_000.0, 0.0, 0.0,
                )));
        }
    });
    // Stereo: the tone is to the right before and after.
    let window = |a: f32, b: f32| {
        let s = &x[((a * 48_000.0) as usize * 2)..((b * 48_000.0) as usize * 2)];
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for f in s.chunks(2) {
            l += f[0] * f[0];
            r += f[1] * f[1];
        }
        (l.sqrt(), r.sqrt())
    };
    let before = window(0.6, 1.4);
    let after = window(1.7, 2.6);
    let level = |w: (f32, f32)| (w.0 * w.0 + w.1 * w.1).sqrt();
    assert!(
        level(after) > level(before) * 0.8 && level(after) < level(before) * 1.25,
        "level jumped: {before:?} -> {after:?}"
    );
    assert!(after.1 > after.0 * 1.5, "no longer on the right: {after:?}");
}

#[test]
fn lightning_strikes_roll_thunder_late() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let ground = DVec3::new(1_200.0, 0.0, 0.0);
    let mut cues = Vec::new();
    let x = record(&mut app, "lightning", 300, |app, i| {
        if i == 15 {
            app.world.write_message(engine_world::LightningStrike {
                from: ground + DVec3::new(200.0, 2_800.0, 0.0),
                to: ground,
                peak_current_ka: 30.0,
                cloud_to_ground: true,
                seed: 5,
            });
            // The weather's blast at the strike point is part of the thunder, not a bomb.
            app.world.write_message(engine_world::WorldImpulse {
                center: ground,
                radius: 14.0,
                strength: 18.0,
                energy_j: 5.0e5,
                heat_c: 0.0,
                source: None,
            });
        }
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(msgs.iter_current_update_messages().map(|c| c.name.clone()));
    });
    assert!(cues.iter().any(|c| c == "thunder"), "{cues:?}");
    assert!(!cues.iter().any(|c| c == "explosion"), "{cues:?}");
    // Silent until the sound has crossed 1.2 km (3.5 s after the flash at 0.5 s), then loud.
    let rms_at = |a: f32, b: f32| rms(&x[(a * 96_000.0) as usize..(b * 96_000.0) as usize]);
    let early = rms_at(0.6, 3.6);
    let rolling = rms_at(4.2, 7.0);
    assert!(
        rolling > 0.02 && rolling > early * 8.0,
        "early {early} rolling {rolling}"
    );
}

#[test]
fn a_waterfall_roars_instead_of_dripping() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let falls = app.world.spawn(Transform::from_xyz(6.0, 0.0, 0.0)).id();
    let mut cues = Vec::new();
    // The water module splashes at the foot of a fall every 0.25 s.
    let x = record(&mut app, "falls", 120, |app, i| {
        if i < 90 && i % 7 == 0 {
            app.world.write_message(engine_world::WaterSplash {
                position: DVec3::new(6.0, 0.0, 0.0),
                velocity: Vec3::new(0.0, -7.0, 0.0),
                radius: 1.0,
                mass_kg: 1.0,
                source: Some(falls),
            });
        }
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(msgs.iter_current_update_messages().map(|c| c.name.clone()));
    });
    let sprays = cues.iter().filter(|c| *c == "spray.water").count();
    let drips = cues.iter().filter(|c| *c == "splash.water").count();
    assert_eq!(sprays, 1, "{cues:?}");
    assert!(drips <= 2, "{cues:?}");
    // A steady roar while it falls, gone after it stops.
    let rms_at = |a: f32, b: f32| rms(&x[(a * 96_000.0) as usize..(b * 96_000.0) as usize]);
    let roaring = rms_at(1.5, 2.8);
    assert!(roaring > 0.005, "falls too quiet: {roaring}");
    let quarter = [
        rms_at(1.5, 1.8),
        rms_at(1.8, 2.1),
        rms_at(2.1, 2.4),
        rms_at(2.4, 2.7),
    ];
    let (lo, hi) = quarter
        .iter()
        .fold((f32::MAX, 0.0f32), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi < lo * 2.0, "pulsing, not roaring: {quarter:?}");
}

#[test]
fn engines_rev_and_tyres_skid() {
    use engine_world::{EngineKind, EngineState, WheelContact, WheelContacts};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let quiet = record(&mut app, "no_car", 30, |_, _| {});
    let baseline = app.world.resource::<Audio>().voice_count();

    // A V8 car 10 m away cruising on concrete, then locking its wheels.
    let concrete = app
        .world
        .resource::<SurfaceMaterials>()
        .id_or_default("concrete");
    let wheels = |speed: f32, slip: f32| WheelContacts {
        wheels: (0..4)
            .map(|k| WheelContact {
                position: DVec3::new(10.0 + (k % 2) as f64 * 1.6, 0.0, (k / 2) as f64 * 2.6),
                surface: concrete,
                rolling_speed: speed,
                slip,
                load_kg: 400.0,
                radius_m: 0.33,
            })
            .collect(),
    };
    let engine = EngineState {
        kind: EngineKind::Piston { cylinders: 8 },
        running: true,
        rpm: 3_000.0,
        idle_rpm: 800.0,
        max_rpm: 7_000.0,
        throttle: 0.6,
        load: 0.6,
        ..Default::default()
    };
    let car = app
        .world
        .spawn((
            Transform::from_xyz(10.8, 0.4, 1.3),
            engine,
            wheels(15.0, 0.0),
        ))
        .id();
    let mut cues = Vec::new();
    let driving = record(&mut app, "car", 60, |app, i| {
        if i == 30 {
            app.world.entity_mut(car).insert(wheels(15.0, 0.8));
        }
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(msgs.iter_current_update_messages().map(|c| c.name.clone()));
    });
    let cruise = rms(&driving[driving.len() / 4..driving.len() / 2]);
    assert!(
        cruise > rms(&quiet) * 3.0 && cruise > 0.005,
        "engine {cruise} vs quiet {}",
        rms(&quiet)
    );
    let count = |name: &str| cues.iter().filter(|c| c.as_str() == name).count();
    assert_eq!(count("engine.piston"), 1, "{cues:?}");
    assert_eq!(count("tyre.skid"), 1, "{cues:?}");
    assert_eq!(app.world.resource::<Audio>().voice_count(), baseline + 2);

    // Parked with the engine off: both fade away.
    app.world.entity_mut(car).insert((
        EngineState {
            running: false,
            rpm: 0.0,
            ..engine
        },
        wheels(0.0, 0.0),
    ));
    record(&mut app, "parked", 60, |_, _| {});
    assert_eq!(app.world.resource::<Audio>().voice_count(), baseline);
}

#[test]
fn a_launch_is_heard_when_its_sound_arrives_and_its_cut_off_later_still() {
    use engine_world::{EngineKind, EngineState};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    // A sounding rocket on its pad 686 m off: two seconds of sound away.
    let rocket = app
        .world
        .spawn((
            Transform::from_xyz(686.0, 1.7, 0.0),
            EngineState {
                kind: EngineKind::Rocket,
                ..Default::default()
            },
        ))
        .id();
    let mut cues = Vec::new();
    // Lit from 0.5 s to 1.5 s (frames at 30 a second).
    let x = record(&mut app, "launch", 140, |app, i| {
        let burning = (15..45).contains(&i);
        *app.world.get_mut::<EngineState>(rocket).unwrap() = EngineState {
            kind: EngineKind::Rocket,
            running: burning,
            thrust_n: if burning { 2.0e5 } else { 0.0 },
            throttle: burning as u8 as f32,
            ..Default::default()
        };
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(msgs.iter_current_update_messages().map(|c| c.name.clone()));
    });
    let fs = x.len() as f32 / (140.0 / 30.0);
    let span = |a: f32, b: f32| rms(&x[(a * fs) as usize..(b * fs) as usize]);
    let (before, during, after) = (span(0.2, 2.3), span(2.7, 3.4), span(4.3, 4.6));
    assert!(during > 0.005 && during > 8.0 * before, "{before} {during}");
    assert!(
        after < 0.3 * during,
        "the cut-off arrives a second after lift-off: {after} {during}"
    );
    assert_eq!(
        cues.iter()
            .filter(|c| c.as_str() == "engine.rocket")
            .count(),
        1,
        "{cues:?}"
    );
}

#[test]
fn the_players_body_shivers_growls_and_retches_and_strangers_are_not_heard() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(-3.0, 1.7, 0.0),
    ));
    let you = app.world.spawn(Transform::from_xyz(0.0, 1.6, 0.0)).id();
    let stranger = app.world.spawn(Transform::from_xyz(60.0, 1.6, 0.0)).id();
    let need = |who: Entity, need: &str, level: u8| StoryEvent {
        kind: "need".into(),
        actor: Some(who),
        item: format!("need.{need}"),
        amount: f64::from(level),
        ..Default::default()
    };
    let mut cues = Vec::new();
    let x = record(&mut app, "needs", 150, |app, i| {
        match i {
            2 => {
                app.world.write_message(need(you, "chill", 3));
                app.world.write_message(need(stranger, "chill", 4));
            }
            40 => {
                app.world.write_message(need(you, "hunger", 3));
            }
            70 => {
                app.world.write_message(need(you, "chill", 1));
            }
            100 => {
                app.world.write_message(StoryEvent {
                    kind: "poisoned".into(),
                    actor: Some(you),
                    item: "item.raw_venison".into(),
                    ..Default::default()
                });
            }
            _ => {}
        }
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(msgs.iter_current_update_messages().map(|c| c.name.clone()));
    });
    let count = |name: &str| cues.iter().filter(|c| c.as_str() == name).count();
    // One shiver: the stranger's cold is not yours to hear.
    assert_eq!(count("needs.shiver"), 1, "{cues:?}");
    assert_eq!(count("needs.stomach"), 1, "{cues:?}");
    assert_eq!(count("needs.relief"), 1, "{cues:?}");
    assert_eq!(count("needs.retch"), 1, "{cues:?}");
    assert!(rms(&x) > 1e-3, "{}", rms(&x));
}

#[test]
fn street_players_are_heard_with_their_crowd_and_far_ones_are_not() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 5.0)));
    app.world.spawn((
        Name::new("puppet booth"),
        Transform::from_xyz(0.0, 0.0, 0.0),
    ));
    app.world.spawn((
        Name::new("busker's hat"),
        Transform::from_xyz(0.0, 0.0, 1.4),
    ));
    let puppeteer = app
        .world
        .spawn((
            Transform::from_xyz(0.0, 0.0, -0.1),
            AnimationParams::default(),
        ))
        .id();
    let juggler = app
        .world
        .spawn((
            Transform::from_xyz(90.0, 0.0, 0.0),
            AnimationParams::default(),
        ))
        .id();
    let crowd: Vec<Entity> = (0..4)
        .map(|k| {
            app.world
                .spawn((
                    Transform::from_xyz(k as f64 - 1.5, 0.0, 4.0),
                    AnimationParams::default(),
                ))
                .id()
        })
        .collect();
    let set = |app: &mut App, e: Entity, name: &str, v: f32| {
        app.world
            .get_mut::<AnimationParams>(e)
            .expect("params")
            .set(name, v);
    };
    let mut cues = Vec::new();
    let x = record(&mut app, "buskers", 240, |app, i| {
        match i {
            0 => {
                set(app, puppeteer, "puppets", 1.0);
                set(app, juggler, "juggle", 1.0);
            }
            60 => {
                // Two in the ring laugh at once: one laugh is heard.
                for &c in &crowd[..2] {
                    app.world.write_message(AnimationTrigger {
                        entity: c,
                        name: "laugh".into(),
                    });
                }
            }
            180 => {
                set(app, puppeteer, "puppets", 0.0);
                for &c in &crowd {
                    set(app, c, "clap", 1.0);
                }
            }
            200 => {
                app.world.write_message(StoryEvent {
                    kind: "toss_coin".into(),
                    actor: Some(crowd[0]),
                    target: Some(puppeteer),
                    amount: 1.0,
                    ..Default::default()
                });
            }
            _ => {}
        }
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(msgs.iter_current_update_messages().map(|c| c.name.clone()));
    });
    let count = |name: &str| cues.iter().filter(|c| c.as_str() == name).count();
    // Six seconds of show: two stretches laid out (to 5 s, then to 10 s).
    assert_eq!(count("busk.puppets"), 2, "{cues:?}");
    assert_eq!(count("busk.laugh"), 1, "{cues:?}");
    assert_eq!(count("busk.applause"), 1, "{cues:?}");
    assert_eq!(count("busk.coin"), 1, "{cues:?}");
    // The juggler across the square, 90 m off, is out of earshot.
    assert_eq!(count("busk.juggle"), 0, "{cues:?}");
    assert!(rms(&x) > 1e-3, "{}", rms(&x));
}

#[test]
fn a_cutpurse_is_heard_close_and_its_catch_across_the_square() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(1.0, 0.0, 0.0)).id();
    let far = app.world.spawn(Transform::from_xyz(20.0, 0.0, 0.0)).id();
    let nip = app.world.spawn(Transform::from_xyz(25.0, 0.0, 5.0)).id();
    let ev = |kind: &str, actor: Entity, target: Option<Entity>| StoryEvent {
        kind: kind.into(),
        actor: Some(actor),
        target,
        amount: 3.0,
        ..Default::default()
    };
    let mut cues = Vec::new();
    let x = record(&mut app, "cutpurse", 300, |app, i| {
        match i {
            // A lift at your elbow is heard; one across the square is not.
            10 => {
                app.world.write_message(ev("cut_purse", nip, Some(near)));
            }
            12 => {
                app.world.write_message(ev("cut_purse", nip, Some(far)));
            }
            60 => {
                app.world.write_message(ev("fled", nip, None));
            }
            90 => {
                app.world.write_message(ev("seized", nip, Some(far)));
            }
            200 => {
                app.world.write_message(ev("purse_gone", near, None));
            }
            _ => {}
        }
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(msgs.iter_current_update_messages().map(|c| c.name.clone()));
    });
    let count = |name: &str| cues.iter().filter(|c| c.as_str() == name).count();
    assert_eq!(count("cutpurse.lift"), 1, "{cues:?}");
    assert_eq!(count("cutpurse.stir"), 1, "{cues:?}");
    assert_eq!(count("cutpurse.seized"), 1, "{cues:?}");
    assert_eq!(count("cutpurse.gone"), 1, "{cues:?}");
    assert!(rms(&x) > 1e-3, "{}", rms(&x));
}

#[test]
fn fog_by_the_sea_brings_the_foghorn_and_the_bell_buoy() {
    let mut app = app();
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Lakeside)));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut cues = Vec::new();
    let mut before = 0;
    let x = record(&mut app, "fog", 300, |app, i| {
        if i == 60 {
            before = cues.len();
            app.world.resource_mut::<engine_world::WeatherState>().fog = 0.9;
        }
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(
            msgs.iter_current_update_messages()
                .filter(|c| c.name.starts_with("fog."))
                .map(|c| c.name.clone()),
        );
    });
    // Clear air: no signals; thick fog by open water: the buoy and the horn.
    assert_eq!(before, 0, "{cues:?}");
    let count = |name: &str| cues.iter().filter(|c| c.as_str() == name).count();
    assert_eq!(count("fog.buoy"), 1, "{cues:?}");
    assert_eq!(count("fog.horn"), 1, "{cues:?}");
    assert!(rms(&x) > 1e-4, "{}", rms(&x));
}

#[test]
fn a_gale_rattles_the_windows_and_doors_of_the_lane_but_a_breeze_does_not() {
    use engine_world::{Portal, PortalKind, Room, WeatherState};
    let mut app = app();
    app.world.spawn((
        Room::new("lane.house", Vec3::new(4.0, 1.5, 3.5)),
        Transform::from_xyz(0.0, 1.5, -3.5),
    ));
    for (kind, x, glass) in [
        (PortalKind::Door, 0.0, 0.0),
        (PortalKind::Window, -2.4, 0.8),
        (PortalKind::Window, 2.4, 0.8),
    ] {
        app.world.spawn((
            Portal {
                kind,
                half_size: Vec2::new(0.5, 0.8),
                open: 0.0,
                glass,
                front: String::new(),
                back: "lane.house".into(),
            },
            Transform::from_xyz(x, 1.3, 0.0),
        ));
    }
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(1.0, 1.7, 5.0)));
    let blow = |app: &mut App, wind: f32| {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.precipitation_mm_h = 0.0;
        w.gustiness = 0.5;
        w.wind = Vec3::new(0.0, 0.0, -wind);
    };
    blow(&mut app, 3.0);
    let mut cues = Vec::new();
    let mut breeze = 0;
    let x = record(&mut app, "gale", 240, |app, i| {
        if i == 90 {
            breeze = cues.len();
            blow(app, 20.0);
        }
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(
            msgs.iter_current_update_messages()
                .filter(|c| c.name.starts_with("gale."))
                .map(|c| c.name.clone()),
        );
    });
    // A breeze stirs nothing; a gale sets the door and both windows going, and the eaves.
    assert_eq!(breeze, 0, "{cues:?}");
    let count = |name: &str| cues.iter().filter(|c| c.as_str() == name).count();
    assert_eq!(count("gale.window"), 2, "{cues:?}");
    assert_eq!(count("gale.door"), 1, "{cues:?}");
    assert_eq!(count("gale.eaves"), 1, "{cues:?}");
    assert!(rms(&x) > 1e-4, "{}", rms(&x));
}

#[test]
fn the_cockerel_crows_at_dawn_and_the_hens_cluck_about_the_yard_by_day() {
    use engine_world::{Room, WeatherState};
    let mut app = app();
    app.world.resource_mut::<AudioSettings>().nature = true;
    app.world.spawn((
        Room::new("yard.farmhouse", Vec3::new(5.0, 1.5, 3.0)),
        Transform::from_xyz(0.0, 1.5, -6.0),
    ));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(1.0, 1.7, 3.0)));
    let sky = |app: &mut App, hour: f32, sun: f32| {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = hour;
        w.sun_direction = Vec3::new(0.3, sun, -0.9).normalize();
        w.precipitation_mm_h = 0.0;
    };
    let listen = |app: &mut App, secs: f32| {
        let mut heard = Vec::new();
        for _ in 0..(secs * 30.0) as usize {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            heard.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("farmyard."))
                    .map(|c| c.name.clone()),
            );
        }
        heard
    };
    let count = |heard: &[String], name: &str| heard.iter().filter(|c| c.as_str() == name).count();
    // Night: nothing. First light: the cockerel, the hens still in.
    sky(&mut app, 1.0, -0.6);
    let night = listen(&mut app, 8.0);
    assert!(night.is_empty(), "{night:?}");
    sky(&mut app, 5.5, -0.12);
    let dawn = listen(&mut app, 20.0);
    assert!(count(&dawn, "farmyard.rooster") >= 1, "{dawn:?}");
    assert_eq!(count(&dawn, "farmyard.hens"), 0, "{dawn:?}");
    // A morning: the hens about the yard.
    sky(&mut app, 9.0, 0.5);
    let day = listen(&mut app, 12.0);
    assert!(count(&day, "farmyard.hens") >= 3, "{day:?}");
}

#[test]
fn sound_travels_at_the_speed_the_air_allows() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let speed = |app: &mut App, celsius: f32| {
        app.world
            .resource_mut::<engine_world::WeatherState>()
            .temperature_c = celsius;
        app.update();
        app.world.resource::<Audio>().speed_of_sound()
    };
    let cold = speed(&mut app, -20.0);
    let mild = speed(&mut app, 15.0);
    let hot = speed(&mut app, 40.0);
    assert!((mild - 343.0).abs() < 3.0, "{mild}");
    assert!(
        cold < mild - 15.0 && hot > mild + 10.0,
        "{cold} {mild} {hot}"
    );
}

#[test]
fn birds_sing_at_dawn_hush_in_rain_and_owls_call_at_night() {
    use engine_world::{PrecipitationKind, WeatherState};
    let mut app = app();
    app.world.resource_mut::<AudioSettings>().nature = true;
    let grass = app
        .world
        .resource::<SurfaceMaterials>()
        .id("grass")
        .expect("grass is built in");
    app.insert_resource(engine_world::Ground(std::sync::Arc::new(Meadow(grass))));
    let listener = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let set_sky = |app: &mut App, hour: f32, sun_elevation: f32, rain: f32| {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.time_of_day_h = hour;
        w.sun_direction = Vec3::new(1.0, sun_elevation, 0.2).normalize();
        w.precipitation_mm_h = rain;
        w.precipitation_kind = if rain > 0.0 {
            PrecipitationKind::Rain
        } else {
            PrecipitationKind::None
        };
    };
    let birds = |app: &mut App, secs: f32| {
        let mut heard = Vec::new();
        for _ in 0..(secs * 30.0) as usize {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            heard.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("bird."))
                    .map(|c| (c.name.clone(), c.position.unwrap_or_default())),
            );
        }
        heard
    };

    // Just before sunrise: the dawn chorus.
    set_sky(&mut app, 5.5, -0.05, 0.0);
    let dawn = birds(&mut app, 20.0);
    let species: BTreeSet<_> = dawn.iter().map(|(n, _)| n.clone()).collect();
    assert!(dawn.len() >= 6, "dawn chorus: {dawn:?}");
    assert!(species.len() >= 2, "one kind of bird only: {species:?}");
    assert!(!species.contains("bird.owl"), "{species:?}");
    // Up in the trees around the listener, not on top of it.
    for (_, p) in &dawn {
        let d = DVec3::new(p.x, 0.0, p.z).length();
        assert!(d > 10.0 && d < 95.0 && p.y > 2.5, "perched at {p}");
    }

    // Heavy rain: the birds stop (songs already going may finish).
    set_sky(&mut app, 9.0, 0.5, 8.0);
    birds(&mut app, 8.0);
    let rain = birds(&mut app, 15.0);
    assert!(rain.is_empty(), "birds sang in the rain: {rain:?}");

    // A dry night: an owl, and nothing else.
    set_sky(&mut app, 1.0, -0.6, 0.0);
    let night = birds(&mut app, 25.0);
    assert!(
        night.iter().any(|(n, _)| n == "bird.owl"),
        "no owl: {night:?}"
    );
    assert!(night.iter().all(|(n, _)| n == "bird.owl"), "{night:?}");

    // Flying 200 m over the meadow at dawn: the birds are far below.
    set_sky(&mut app, 5.5, -0.05, 0.0);
    app.world
        .entity_mut(listener)
        .insert(Transform::from_xyz(0.0, 200.0, 0.0));
    birds(&mut app, 10.0);
    let aloft = birds(&mut app, 8.0);
    assert!(aloft.is_empty(), "birds sang up in the sky: {aloft:?}");
}

/// Flat grass everywhere.
struct Meadow(engine_world::SurfaceId);

impl engine_world::GroundQuery for Meadow {
    fn sample(&self, _: DVec3) -> Option<engine_world::GroundSample> {
        Some(engine_world::GroundSample {
            height: 0.0,
            normal: Vec3::Y,
            surface: self.0,
        })
    }
}

/// Level of the `hz` tone in the left channel of an interleaved stereo recording.
fn tone_level(samples: &[f32], hz: f32, fs: f32) -> f32 {
    let w = std::f32::consts::TAU * hz / fs;
    let (mut re, mut im) = (0.0f32, 0.0f32);
    for (n, frame) in samples.chunks(2).enumerate() {
        re += frame[0] * (w * n as f32).cos();
        im += frame[0] * (w * n as f32).sin();
    }
    (re * re + im * im).sqrt() / (samples.len() / 2).max(1) as f32
}

/// [`tone_level`] summed over `lo..hi` Hz (a take may play a little higher or lower).
fn band_level(samples: &[f32], lo: f32, hi: f32, fs: f32) -> f32 {
    let mut sum = 0.0;
    let mut hz = lo;
    while hz <= hi {
        sum += tone_level(samples, hz, fs).powi(2);
        hz += 4.0;
    }
    sum.sqrt()
}

#[test]
fn recorded_takes_play_where_there_are_some_and_the_synthesis_everywhere_else() {
    use engine_audio::samples::{Gait, SampleBank, Take, TakeSet};
    use engine_audio::{FootstepSamples, RecordedSteps};
    // A "recording" of concrete that is a 2 kHz tone burst, so it is easy to find.
    let fs = 48_000.0;
    let tone: Vec<f32> = (0..(0.25 * fs) as usize)
        .map(|i| {
            let t = i as f32 / fs;
            (std::f32::consts::TAU * 2_000.0 * t).sin() * (-t * 10.0).exp()
        })
        .collect();
    // Takes come levelled to unit loudness.
    let l = engine_audio::samples::loudness(&tone, fs);
    let tone: Vec<f32> = tone.iter().map(|v| v / l).collect();
    let take = |k: f32| Take {
        pcm: tone.iter().map(|v| v * k).collect::<Vec<_>>().into(),
        sample_rate: fs,
        gait: Gait::Walk,
        source: "tone".into(),
        stats: Default::default(),
    };
    // `switch`: the walker's RecordedSteps (None: it has none); `kind`: what touches down.
    let paw_tone: Vec<f32> = (0..(0.15 * fs) as usize)
        .map(|i| {
            let t = i as f32 / fs;
            (std::f32::consts::TAU * 3_000.0 * t).sin()
                * (t / 0.005).min((0.15 - t) / 0.005).min(1.0)
        })
        .collect();
    let l = engine_audio::samples::loudness(&paw_tone, fs);
    let paw_take = |k: f32| Take {
        pcm: paw_tone
            .iter()
            .map(|v| v * k / l)
            .collect::<Vec<_>>()
            .into(),
        sample_rate: fs,
        gait: Gait::Walk,
        source: "paw".into(),
        stats: Default::default(),
    };
    let heard = |surface: &str, recorded: bool, switch: Option<bool>, kind: ContactKind| {
        let mut app = app();
        app.world.resource_mut::<AudioSettings>().recorded_footsteps = recorded;
        let mut bank = SampleBank::default();
        bank.surfaces.insert(
            "concrete".into(),
            TakeSet::new(vec![take(1.0), take(0.9), take(1.1)]),
        );
        // The dog's paws on hard ground play a steady 3 kHz tap.
        bank.paws.insert(
            "hard".into(),
            TakeSet::new(vec![paw_take(1.0), paw_take(0.9), paw_take(1.1)]),
        );
        app.insert_resource(FootstepSamples::from_bank(bank));
        app.world
            .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
        let walker = match switch {
            Some(enabled) => app.world.spawn(RecordedSteps { enabled }).id(),
            None => app.world.spawn_empty().id(),
        };
        let s = surface.to_string();
        let x = record(
            &mut app,
            &format!("takes_{surface}_{recorded}_{switch:?}_{kind:?}"),
            120,
            |app, i| {
                if i % 10 == 0 {
                    let id = app.world.resource::<SurfaceMaterials>().id(&s);
                    app.world.write_message(GroundContact {
                        position: DVec3::new(0.3, 0.0, -0.5),
                        normal: Vec3::Y,
                        size: [0.1, 0.27],
                        yaw: 0.0,
                        load_kg: if kind == ContactKind::Paw { 11.0 } else { 75.0 },
                        speed: 1.4,
                        kind,
                        surface: id,
                        entity: Some(walker),
                    });
                }
            },
        );
        let fs = app.world.resource::<Audio>().sample_rate();
        let hz = if kind == ContactKind::Paw {
            3_000.0
        } else {
            2_000.0
        };
        // Levels as the takes are levelled: K-weighted loudness (a pure tone above 1.7 kHz
        // measures 4 dB louder than its RMS), of the left channel.
        let left: Vec<f32> = x.chunks(2).map(|f| f[0]).collect();
        (
            // Each walker's shoes and each step move a take up to a few semitones.
            band_level(&x, hz * 0.8, hz * 1.25, fs),
            engine_audio::samples::loudness(&left, fs),
        )
    };
    let foot = ContactKind::Foot;
    let (with, level) = heard("concrete", true, None, foot);
    let (without, synth_level) = heard("concrete", false, None, foot);
    // Twelve steps each, so the synthesized step's random spectrum averages out: which seeds
    // a step gets shifts with every system added to the schedule.
    assert!(with > without * 2.0, "the take plays: {with} vs {without}");
    // Levelled to the synthesized step, within a few dB.
    let ratio = level / synth_level;
    assert!((0.5..2.0).contains(&ratio), "level ratio {ratio}");
    // Grass has no takes: synthesized, and no tone.
    let (grass, grass_level) = heard("grass", true, None, foot);
    assert!(
        grass < with * 0.1 && grass_level > 0.001,
        "{grass} {grass_level}"
    );
    // A walker can be kept synthesized (as if takes were off); one that allows takes plays
    // them.
    let (off, off_level) = heard("concrete", true, Some(false), foot);
    assert!(
        (off - without).abs() <= without * 0.05 && off_level > 0.001,
        "{off} vs {without}, {off_level}"
    );
    let (on, _) = heard("concrete", true, Some(true), foot);
    assert!(on > without * 2.5, "{on} vs {without}");
    // Paws play their own takes (a wooden floor is hard ground), levelled to the synthesized
    // paw.
    let paw = ContactKind::Paw;
    let (paw_with, paw_level) = heard("wood", true, None, paw);
    let (paw_without, paw_synth) = heard("wood", false, None, paw);
    assert!(paw_with > paw_without * 2.5, "{paw_with} vs {paw_without}");
    let ratio = paw_level / paw_synth;
    assert!((0.5..2.0).contains(&ratio), "paw level ratio {ratio}");
    // Hooves have no takes here: synthesized, as with takes off.
    let (hoof, _) = heard("rock", true, None, ContactKind::Hoof);
    let (hoof_synth, _) = heard("rock", false, None, ContactKind::Hoof);
    assert!(
        (hoof - hoof_synth).abs() <= hoof_synth * 0.05,
        "{hoof} vs {hoof_synth}"
    );
}

#[test]
fn under_a_real_clock_offline_sound_is_mixed_on_a_worker_and_still_plays_out() {
    let mut app = app();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Realtime);
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update();
    step_on(&mut app, "gravel", DVec3::new(1.0, 0.0, 0.0));
    app.update();
    assert!(app.world.resource::<Audio>().offline_on_a_worker());
    // The worker mixes as time passes, between frames: the step is heard.
    for _ in 0..60 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.update();
        if app.world.resource::<Audio>().meters().master_peak > 0.001 {
            return;
        }
    }
    panic!("the footstep was never heard");
}

#[test]
fn a_spoken_line_is_heard_subtitled_and_keeps_the_mouth_in_time() {
    use engine_world::{LineKind, Speaking, SpokenLine, Subtitles};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let farmer = app.world.spawn(Transform::from_xyz(0.0, 0.0, -2.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -80.0)).id();
    let text = "Board's on the rail by the door. Mind the dog.";
    let samples = record(&mut app, "line", 90, |app, i| {
        if i == 1 {
            app.world.write_message(SpokenLine {
                speaker_name: "Ostrow".into(),
                run: 7,
                ..SpokenLine::new(farmer, "Ostrow", text)
            });
            // A bark far off: neither voiced nor shown.
            app.world.write_message(SpokenLine {
                kind: LineKind::Bark,
                ..SpokenLine::new(far, "Shepherd", "Hup! Hup!")
            });
        }
        if i == 5 {
            let subs = app.world.resource::<Subtitles>();
            assert_eq!(subs.lines.len(), 1, "{:?}", subs.lines);
            let l = &subs.lines[0];
            assert_eq!((l.text.as_str(), l.run), (text, 7));
            assert!(l.loudness > 0.5 && l.direction.z < -0.5, "{l:?}");
            let s = app.world.get::<Speaking>(farmer).expect("speaking");
            let voice = l.secs;
            assert!(
                (s.duration - voice).abs() < 1e-3,
                "{} vs {voice}",
                s.duration
            );
        }
    });
    let level = rms(&samples[..samples.len().min(48_000 * 2 * 2)]);
    assert!(level > 0.005, "the line is heard: {level}");
    // It ends, and so does its subtitle.
    record(&mut app, "after_line", 90, |_, _| {});
    assert!(app.world.resource::<Subtitles>().lines.is_empty());
}

#[test]
fn a_crowd_behind_a_shut_door_is_muffled_and_fills_the_room_inside() {
    use engine_audio::Crowd;
    use engine_world::{Portal, Room};
    let mut app = app();
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(0.0, 1.6, 10.0),
        ))
        .id();
    // A taproom 10 x 4 x 8 m with a door in its south wall, full of people.
    app.world.spawn((
        Room {
            reverb_s: 0.7,
            ..Room::new("valley.tavern", Vec3::new(5.0, 2.0, 4.0))
        },
        Crowd {
            people: 20,
            half_extents: Vec3::new(5.0, 2.0, 4.0),
            ..Default::default()
        },
        Transform::from_xyz(0.0, 2.0, 0.0),
    ));
    let door = app
        .world
        .spawn((
            Portal {
                front: String::new(),
                back: "valley.tavern".into(),
                open: 0.0,
                ..Default::default()
            },
            Transform::from_xyz(0.0, 1.0, 4.0),
        ))
        .id();
    let shut = record(&mut app, "door_shut", 120, |_, _| {});
    app.world.get_mut::<Portal>(door).unwrap().open = 1.0;
    let open = record(&mut app, "door_open", 120, |_, _| {});
    let tail = |x: &[f32]| x[x.len() / 2..].to_vec();
    let (shut, open) = (tail(&shut), tail(&open));
    assert!(
        rms(&open) > rms(&shut) * 2.0,
        "the open door lets the room out: {} vs {}",
        rms(&open),
        rms(&shut)
    );
    assert!(
        brightness(&open) > brightness(&shut) * 1.25,
        "and its highs: {} vs {}",
        brightness(&open),
        brightness(&shut)
    );
    // Inside: the room is around you.
    *app.world.get_mut::<Transform>(ears).unwrap() = Transform::from_xyz(0.0, 1.6, 0.0);
    let inside = tail(&record(&mut app, "inside", 120, |_, _| {}));
    assert!(
        rms(&inside) > rms(&open),
        "{} vs {}",
        rms(&inside),
        rms(&open)
    );
}

#[test]
fn indoors_the_rain_drums_on_the_roof_and_pours_off_the_eaves_at_the_door() {
    use engine_world::{Portal, PrecipitationKind, Room, WeatherState};
    let mut app = app();
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.precipitation_mm_h = 8.0;
        w.precipitation_kind = PrecipitationKind::Rain;
    }
    let ears = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(0.0, 1.6, 12.0),
        ))
        .id();
    // A cottage 8 x 3 x 6 m (no roof collider: a plain wooden roof is assumed).
    app.world.spawn((
        Room::new("cottage", Vec3::new(4.0, 1.5, 3.0)),
        Transform::from_xyz(0.0, 1.5, 0.0),
    ));
    let door = app
        .world
        .spawn((
            Portal {
                front: String::new(),
                back: "cottage".into(),
                ..Default::default()
            },
            Transform::from_xyz(0.0, 1.05, 3.0),
        ))
        .id();
    let tail = |x: &[f32]| x[x.len() / 2..].to_vec();
    let outside = tail(&record(&mut app, "rain_outside", 150, |_, _| {}));
    *app.world.get_mut::<Transform>(ears).unwrap() = Transform::from_xyz(0.0, 1.6, -1.0);
    let shut = tail(&record(&mut app, "rain_inside_shut", 150, |_, _| {}));
    // Through walls alone the rain would be ~16 dB down; the roof overhead keeps it near.
    assert!(
        rms(&shut) > rms(&outside) * 0.3,
        "the roof drums overhead: {} inside vs {} outside",
        rms(&shut),
        rms(&outside)
    );
    assert!(
        brightness(&shut) < brightness(&outside),
        "and duller than the open rain: {} vs {}",
        brightness(&shut),
        brightness(&outside)
    );
    app.world.get_mut::<Portal>(door).unwrap().open = 1.0;
    let open = tail(&record(&mut app, "rain_inside_open", 150, |_, _| {}));
    assert!(
        rms(&open) > rms(&shut) * 1.1,
        "the open door lets the rain and the water off the eaves in: {} vs {}",
        rms(&open),
        rms(&shut)
    );
}

#[test]
fn hail_clatters_harder_than_rain_and_a_blizzard_hisses() {
    use engine_world::{PrecipitationKind, WeatherState};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)));
    let set = |app: &mut App, kind: PrecipitationKind, mm_h: f32, wind: f32| {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.precipitation_kind = kind;
        w.precipitation_mm_h = mm_h;
        w.wind = Vec3::new(wind, 0.0, 0.0);
    };
    let tail = |x: &[f32]| x[x.len() / 2..].to_vec();
    let spiky = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs())) / rms(x).max(1e-9);
    set(&mut app, PrecipitationKind::Rain, 10.0, 0.0);
    let rain = tail(&record(&mut app, "rain_for_hail", 120, |_, _| {}));
    set(&mut app, PrecipitationKind::Hail, 10.0, 0.0);
    let hail = tail(&record(&mut app, "hail", 120, |_, _| {}));
    assert!(
        rms(&hail) > 1.5 * rms(&rain) && spiky(&hail) > 0.8 * spiky(&rain),
        "hailstones clatter louder than the patter of rain: {} vs {}",
        rms(&hail),
        rms(&rain)
    );
    set(&mut app, PrecipitationKind::Snow, 3.0, 0.5);
    let still = tail(&record(&mut app, "snow_still", 120, |_, _| {}));
    set(&mut app, PrecipitationKind::Snow, 3.0, 18.0);
    let storm = tail(&record(&mut app, "snow_storm", 150, |_, _| {}));
    assert!(
        brightness(&storm) > brightness(&still) && rms(&storm) > 4.0 * rms(&still),
        "the blizzard hisses: {} vs {}",
        rms(&storm),
        rms(&still)
    );
}

#[test]
fn animal_calls_are_heard_as_far_as_they_carry() {
    use engine_world::AnimalCall;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)));
    let wolf = app.world.spawn(Transform::from_xyz(300.0, 0.8, 0.0)).id();
    let call = |app: &mut App, species: &str, call: &str, x: f64| {
        app.world.write_message(AnimalCall {
            entity: wolf,
            position: DVec3::new(x, 0.8, 0.0),
            species: species.into(),
            call: call.into(),
            urgency: 0.5,
        });
    };
    let cues = |app: &mut App| -> Vec<String> {
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .map(|c| c.name.clone())
            .collect()
    };
    app.update();
    // A howl carries 300 m; a growl doesn't.
    call(&mut app, "wolf", "howl", 300.0);
    app.update();
    assert!(cues(&mut app).contains(&"animal.wolf.howl".to_string()));
    call(&mut app, "wolf", "growl", 300.0);
    app.update();
    assert!(cues(&mut app).iter().all(|c| !c.starts_with("animal.")));
    // A dog barking in the yard is heard over the quiet (the howl rings on).
    let dog = app.world.spawn(Transform::from_xyz(8.0, 0.5, 3.0)).id();
    let quiet = record(&mut app, "no_barks", 60, |_, _| {});
    let barks = record(&mut app, "barks", 60, |app, i| {
        if i == 2 {
            app.world.write_message(AnimalCall {
                entity: dog,
                position: DVec3::new(8.0, 0.5, 3.0),
                species: "dog".into(),
                call: "bark".into(),
                urgency: 1.0,
            });
        }
    });
    assert!(
        rms(&barks) > rms(&quiet) * 2.5,
        "{} vs {}",
        rms(&barks),
        rms(&quiet)
    );
}

#[test]
fn blows_are_heard_by_what_they_strike_and_guards_ring() {
    use engine_world::{
        Appearance, AttackPhase, AttackWindow, BodyHit, BodyZone, DamageEvent, DamageKind,
        ItemClass, Loadout, MeleeContact, MeleeJudge,
    };
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)));
    let mut look = Appearance::default();
    look.outfit.top = "mail".into();
    let sword = Loadout {
        main: ItemClass::OneHandedBlade,
        off: ItemClass::Shield,
        two_handed: false,
    };
    let axe = Loadout {
        main: ItemClass::Axe,
        ..Default::default()
    };
    let knight = app
        .world
        .spawn((Transform::from_xyz(0.0, 0.0, -3.0), look, sword))
        .id();
    let axeman = app
        .world
        .spawn((Transform::from_xyz(0.0, 0.0, -1.5), axe))
        .id();
    let cues = |app: &mut App| -> Vec<String> {
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .map(|c| c.name.clone())
            .collect()
    };
    let blow = |target, source, y: f64| DamageEvent {
        target,
        amount: 20.0,
        kind: DamageKind::Slash,
        point: DVec3::new(0.0, y, -2.5),
        impulse: Vec3::ZERO,
        source: Some(source),
    };
    app.update();
    // No judge: the struck part comes from the blow's height; the knight's chest wears mail.
    app.world.write_message(blow(knight, axeman, 1.3));
    app.update();
    assert!(cues(&mut app).contains(&"melee.axe.mail".to_string()));
    // A judge names the part: the hand is bare.
    app.insert_resource(MeleeJudge {
        judged_by: "test".into(),
    });
    app.world.write_message(MeleeContact {
        blow: blow(knight, axeman, 1.0),
        item: ItemClass::Axe,
        off_hand: false,
        entry: None,
        edge_dir: None,
        bone: None,
    });
    app.world.write_message(blow(knight, axeman, 1.0));
    app.world.write_message(BodyHit {
        target: knight,
        attacker: Some(axeman),
        zone: BodyZone::HandL,
        approach: Default::default(),
        bone: None,
        point: Vec3::ZERO,
        kind: DamageKind::Slash,
        energy_j: 50.0,
        cut_quality: 0.9,
        blocked_by: None,
    });
    app.update();
    assert!(cues(&mut app).contains(&"melee.axe.flesh".to_string()));
    // Judged with no body hit: the knight's shield took it.
    app.world.write_message(MeleeContact {
        blow: blow(knight, axeman, 1.2),
        item: ItemClass::Axe,
        off_hand: false,
        entry: None,
        edge_dir: None,
        bone: None,
    });
    app.world.write_message(blow(knight, axeman, 1.2));
    app.update();
    assert!(cues(&mut app).contains(&"melee.axe.shield".to_string()));
    // The knight swings: a sword's swing; then it snaps back with nothing landed, turned
    // aside by the axe's haft.
    let window = |phase| AttackWindow {
        phase: Some(phase),
        name: "attack_light".into(),
        phase_secs: 0.0,
        phase_length_secs: 0.12,
        ..Default::default()
    };
    for _ in 0..10 {
        app.update();
    }
    app.world.entity_mut(knight).insert((
        window(AttackPhase::Active),
        Transform::from_xyz(0.0, 0.0, -3.0).looking_at(DVec3::new(0.0, 0.0, -1.5), Vec3::Y),
    ));
    app.update();
    assert!(cues(&mut app).contains(&"swing.blade".to_string()));
    app.world
        .entity_mut(knight)
        .insert(window(AttackPhase::Cancel));
    app.update();
    assert!(
        cues(&mut app).contains(&"parry.blade.steel".to_string()),
        "{:?}",
        cues(&mut app)
    );
}

#[test]
fn a_wood_on_one_side_rustles_on_that_side() {
    use engine_world::{ForestCover, ForestQuery, ForestSample};
    struct EastWood;
    impl ForestQuery for EastWood {
        fn sample(&self, p: DVec3) -> Option<ForestSample> {
            (p.x > 4.0).then_some(ForestSample {
                density: 0.9,
                conifer: 0.0,
            })
        }
    }
    let run = |wood: bool| {
        let mut app = app();
        app.world.resource_mut::<AudioSettings>().woods = true;
        app.world
            .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)));
        app.world.resource_mut::<engine_world::WeatherState>().wind = Vec3::new(0.0, 0.0, 14.0);
        if wood {
            app.insert_resource(ForestCover(std::sync::Arc::new(EastWood)));
        }
        for _ in 0..30 {
            app.update();
        }
        let x = record(
            &mut app,
            if wood { "east_wood" } else { "no_wood" },
            90,
            |_, _| {},
        );
        let side = |c: usize| -> Vec<f32> { x.iter().skip(c).step_by(2).copied().collect() };
        (rms(&side(0)), rms(&side(1)))
    };
    let (l0, r0) = run(false);
    let (l1, r1) = run(true);
    // In a strong wind a wood roars over the meadow grass it replaces.
    assert!(r1 > 1.5 * r0.max(1e-5), "the wood is heard: {r0} -> {r1}");
    assert!(r1 > 1.5 * l1, "on the right: L {l1} R {r1}");
    let _ = l0;
}

#[test]
fn under_trees_the_crowns_catch_the_rain_and_drip_after_it_stops() {
    use engine_audio::woods::Canopy;
    use engine_world::{ForestCover, ForestQuery, ForestSample, WeatherState};
    struct Beech;
    impl ForestQuery for Beech {
        fn sample(&self, _p: DVec3) -> Option<ForestSample> {
            Some(ForestSample {
                density: 0.9,
                conifer: 0.0,
            })
        }
    }
    let mut app = app();
    app.world.resource_mut::<AudioSettings>().woods = true;
    app.insert_resource(ForestCover(std::sync::Arc::new(Beech)));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)));
    {
        let mut w = app.world.resource_mut::<WeatherState>();
        w.precipitation_mm_h = 5.0;
        w.precipitation_kind = engine_world::PrecipitationKind::Rain;
    }
    let mut heard = false;
    for _ in 0..60 {
        app.update();
        heard |= app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .any(|c| c.name == "woods.rain");
    }
    assert!(heard, "rain on the crowns is heard");
    assert!(app.world.resource::<Canopy>().interception > 0.5);
    // Rain fills the crowns; once it stops they go on dripping.
    for _ in 0..600 {
        app.update();
    }
    app.world.resource_mut::<WeatherState>().precipitation_mm_h = 0.0;
    let drips = record(&mut app, "drips", 90, |_, _| {});
    assert!(rms(&drips) > 1e-4, "drips: {}", rms(&drips));
}

#[test]
fn a_room_full_of_people_is_heard_as_a_crowd_of_that_many() {
    use engine_audio::Crowd;
    use engine_audio::crowd::RoomCrowd;
    use engine_world::{Appearance, Room, SpotKind, SpotTaken, UseSpot};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)));
    // A taproom 10 x 4 x 8 m with no crowd of the game's own: six at the tables, one asleep
    // on a bench bed, and nobody else.
    app.world.spawn((
        Room::new("valley.tavern", Vec3::new(5.0, 2.0, 4.0)),
        Transform::from_xyz(0.0, 2.0, 0.0),
    ));
    let guests: Vec<Entity> = (0..6)
        .map(|i| {
            app.world
                .spawn((
                    Appearance::default(),
                    Transform::from_xyz(-3.0 + i as f64, 0.0, 1.5),
                ))
                .id()
        })
        .collect();
    let sleeper = app
        .world
        .spawn((Appearance::default(), Transform::from_xyz(4.0, 0.3, -3.0)))
        .id();
    app.world.spawn((
        UseSpot::new(SpotKind::Bed),
        SpotTaken { by: sleeper },
        Transform::from_xyz(4.0, 0.3, -3.2),
    ));
    let full = record(&mut app, "room_crowd_full", 120, |_, _| {});
    let crowds: Vec<(String, u32)> = app
        .world
        .query::<(&RoomCrowd, &Crowd)>()
        .iter(&app.world)
        .map(|(r, c)| (r.room.clone(), c.people))
        .collect();
    assert_eq!(crowds, vec![("valley.tavern".to_string(), 6)]);
    // Four go home: two left are no crowd, and it fades out.
    for &g in &guests[..4] {
        *app.world.get_mut::<Transform>(g).unwrap() = Transform::from_xyz(0.0, 0.0, 40.0);
    }
    let emptied = record(&mut app, "room_crowd_emptied", 150, |_, _| {});
    let people = app
        .world
        .query::<&Crowd>()
        .iter(&app.world)
        .map(|c| c.people)
        .collect::<Vec<_>>();
    assert_eq!(people, vec![2]);
    let tail = |x: &[f32]| x[x.len() * 3 / 4..].to_vec();
    assert!(
        rms(&tail(&full)) > 0.003 && rms(&tail(&emptied)) < rms(&tail(&full)) * 0.1,
        "full {} vs emptied {}",
        rms(&tail(&full)),
        rms(&tail(&emptied))
    );
}

/// Evidence for the room crowds: a taproom filling from 1 to 24 guests over 48 s with the
/// listener at a table, then emptying. `ENGINE_AUDIO_CLIPS=<dir>`.
#[test]
#[ignore]
fn render_the_tavern_filling_up() {
    use engine_world::{Appearance, Room};
    let dir = std::path::PathBuf::from(
        std::env::var("ENGINE_AUDIO_CLIPS").unwrap_or_else(|_| "target/clips".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = app();
    app.insert_resource(engine_audio::recordings::Recordings::with_root(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"),
    ));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.2, 0.0)));
    app.world.spawn((
        Room {
            reverb_s: 0.55,
            ..Room::new("valley.tavern.common", Vec3::new(6.0, 2.0, 5.0))
        },
        Transform::from_xyz(0.0, 2.0, 0.0),
    ));
    // Let the recordings load before the clip starts.
    for _ in 0..60 {
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let path = dir.join("tavern_filling.wav");
    app.world
        .resource_mut::<Audio>()
        .start_recording(&path, 120.0)
        .expect("record");
    let mut guests: Vec<Entity> = Vec::new();
    for frame in 0..(30 * 64) {
        let t = frame as f64 / 30.0;
        // One more every 2 s up to 24, a hold, then they leave two a second.
        let want = if t < 48.0 {
            (t / 2.0) as usize + 1
        } else {
            24usize.saturating_sub(((t - 52.0).max(0.0) * 2.0) as usize)
        };
        while guests.len() < want {
            let i = guests.len() as f64;
            let at = Transform::from_xyz(-5.0 + (i * 2.3) % 10.0, 0.0, -4.0 + (i * 1.7) % 8.0);
            guests.push(app.world.spawn((Appearance::default(), at)).id());
        }
        while guests.len() > want {
            let g = guests.pop().unwrap();
            app.world.despawn(g);
        }
        app.update();
    }
    app.world
        .resource_mut::<Audio>()
        .stop_recording()
        .expect("stop");
    println!("{}", path.display());
}

#[test]
fn a_wolf_bites_and_a_boar_gores_instead_of_swinging_swords() {
    use engine_world::animation::BodyRequest;
    use engine_world::{Appearance, DamageEvent, DamageKind};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)));
    let hand = app
        .world
        .spawn((Transform::from_xyz(0.0, 0.0, -2.0), Appearance::default()))
        .id();
    let wolf = app
        .world
        .spawn((
            Transform::from_xyz(0.0, 0.0, -1.0),
            BodyRequest::new("wolf"),
        ))
        .id();
    // A bear with no body of its own yet: still an animal, so still jaws.
    let bear = app.world.spawn(Transform::from_xyz(1.0, 0.0, -1.0)).id();
    let boar = app
        .world
        .spawn((
            Transform::from_xyz(-1.0, 0.0, -1.0),
            BodyRequest::new("boar"),
        ))
        .id();
    let cues = |app: &mut App| -> Vec<String> {
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .map(|c| c.name.clone())
            .collect()
    };
    app.update();
    for (who, y, want) in [
        (wolf, 0.6, "melee.bite."),
        (bear, 1.0, "melee.bite."),
        (boar, 0.6, "melee.tusk."),
    ] {
        app.world.write_message(DamageEvent {
            target: hand,
            amount: 8.0,
            kind: DamageKind::Slash,
            point: DVec3::new(0.0, y, -1.6),
            impulse: Vec3::ZERO,
            source: Some(who),
        });
        app.update();
        let heard = cues(&mut app);
        assert!(
            heard.iter().any(|c| c.starts_with(want)),
            "{want}: {heard:?}"
        );
        for _ in 0..3 {
            app.update();
        }
    }
}

#[test]
fn people_about_outdoors_near_you_are_heard_as_a_street_crowd() {
    use engine_audio::Crowd;
    use engine_audio::crowd::{RoomCrowd, STREET};
    use engine_world::Appearance;
    let mut app = app();
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)))
        .id();
    // Five at a market 12 m off, two far up the road.
    for i in 0..5 {
        app.world.spawn((
            Appearance::default(),
            Transform::from_xyz(10.0 + i as f64, 0.0, 6.0),
        ));
    }
    for i in 0..2 {
        app.world.spawn((
            Appearance::default(),
            Transform::from_xyz(0.0, 0.0, 200.0 + i as f64),
        ));
    }
    for _ in 0..40 {
        app.update();
    }
    let street = |app: &mut App| -> Vec<(u32, f64)> {
        app.world
            .query::<(&RoomCrowd, &Crowd, &Transform)>()
            .iter(&app.world)
            .filter(|(r, _, _)| r.room == STREET)
            .map(|(_, c, t)| (c.people, t.translation.x))
            .collect()
    };
    let got = street(&mut app);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].0, 5);
    assert!((got[0].1 - 12.0).abs() < 0.6, "{got:?}");
    // Walk up the road: the market falls out of reach and the two there are no crowd.
    *app.world.get_mut::<Transform>(ears).unwrap() = Transform::from_xyz(0.0, 1.6, 190.0);
    for _ in 0..40 {
        app.update();
    }
    assert_eq!(street(&mut app)[0].0, 2);
}

#[test]
fn a_lit_hearth_is_heard_and_its_flames_and_glow_are_one_fire() {
    use engine_audio::hearths::Hearth;
    let mut app = app();
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)))
        .id();
    // The tavern's hearth as the game names it: its flames and its glow, half a metre apart.
    app.world.spawn((
        Name::new("tavern hearth fire"),
        Transform::from_xyz(5.0, 0.3, 0.0),
    ));
    app.world.spawn((
        Name::new("tavern hearth glow"),
        Transform::from_xyz(5.4, 0.6, 0.0),
    ));
    // A fire the game marked as out, and a campfire far off.
    app.world.spawn((
        Hearth {
            lit: false,
            ..Hearth::FIREPLACE
        },
        Transform::from_xyz(-3.0, 0.3, 0.0),
    ));
    app.world
        .spawn((Name::new("campfire"), Transform::from_xyz(0.0, 0.0, 150.0)));
    let mut heard = Vec::new();
    let run = |app: &mut App, heard: &mut Vec<DVec3>| {
        for _ in 0..30 {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            heard.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name == "hearth")
                    .filter_map(|c| c.position),
            );
        }
    };
    run(&mut app, &mut heard);
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!((heard[0].x - 5.0).abs() < 0.5, "{heard:?}");
    // Walk to the campfire: it is heard too.
    *app.world.get_mut::<Transform>(ears).unwrap() = Transform::from_xyz(0.0, 1.6, 145.0);
    run(&mut app, &mut heard);
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!((heard[1].z - 150.0).abs() < 0.5, "{heard:?}");
}

#[test]
fn the_town_bell_strikes_the_hour_and_rings_when_asked() {
    use engine_audio::bells::{Bell, RingBell, Ringing};
    use engine_world::GameClock;
    let mut app = app();
    app.insert_resource(GameClock::at(0, 8.95));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 0.0)));
    // The bell crane as the city names it, a ship's bell (it keeps no hours) and the
    // village of Halfbell's sign (no bell at all).
    app.world.spawn((
        Name::new("bell_crane"),
        Transform::from_xyz(40.0, 18.0, 0.0),
    ));
    app.world.spawn((
        Name::new("ship's bell"),
        Transform::from_xyz(10.0, 1.0, 0.0),
    ));
    app.world
        .spawn((Name::new("Halfbell"), Transform::from_xyz(5.0, 1.0, 0.0)));
    let bells = |app: &mut App, frames: usize| {
        let mut n = Vec::new();
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name == "bell")
                    .filter_map(|c| c.position),
            );
        }
        n
    };
    assert!(bells(&mut app, 5).is_empty(), "no bell before the hour");
    // Nine o'clock: the crane's bell, and only it.
    app.world.resource_mut::<GameClock>().seconds = 9.01 * 3_600.0;
    let heard = bells(&mut app, 5);
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!((heard[0].x - 40.0).abs() < 0.5);
    // Still nine: nothing more.
    assert!(bells(&mut app, 30).is_empty());
    // A script rings an alarm in another ward.
    app.world.write_message(RingBell {
        bell: None,
        position: DVec3::new(-60.0, 10.0, 0.0),
        kind: Some(Bell::TOWER),
        ringing: Ringing::Alarm { secs: 5.0 },
    });
    let heard = bells(&mut app, 3);
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!((heard[0].x + 60.0).abs() < 0.5);
}

/// Open water everywhere (3 m deep) with one raft on it: a deck 12 m square, 0.6 m over the
/// water, around the origin.
struct Raft;

impl engine_world::WaterQuery for Raft {
    fn sample(&self, _: DVec3) -> Option<engine_world::WaterSample> {
        Some(engine_world::WaterSample {
            surface_height: 0.0,
            depth: 3.0,
            velocity: Vec3::ZERO,
            normal: Vec3::Y,
        })
    }
}

impl engine_world::physics::PhysicsQuery for Raft {
    fn raycast(
        &self,
        origin: DVec3,
        dir: Vec3,
        max_distance: f32,
        _: &engine_world::physics::QueryFilter,
    ) -> Option<engine_world::physics::Hit> {
        let on = origin.x.abs() < 6.0 && origin.z.abs() < 6.0;
        if dir.y > -0.9 || !on || origin.y < 0.6 {
            return None;
        }
        let t = (origin.y - 0.6) as f32;
        (t <= max_distance).then(|| engine_world::physics::Hit {
            entity: Entity::PLACEHOLDER,
            point: DVec3::new(origin.x, 0.6, origin.z),
            normal: Vec3::Y,
            distance: t,
            surface: engine_world::SurfaceId(0),
        })
    }
    fn shapecast(
        &self,
        _: &engine_world::physics::ColliderShape,
        _: DVec3,
        _: Quat,
        _: Vec3,
        _: f32,
        _: &engine_world::physics::QueryFilter,
    ) -> Option<engine_world::physics::Hit> {
        None
    }
    fn overlap(
        &self,
        _: &engine_world::physics::ColliderShape,
        _: DVec3,
        _: Quat,
        _: &engine_world::physics::QueryFilter,
        _: &mut Vec<Entity>,
    ) {
    }
    fn closest_point(
        &self,
        _: DVec3,
        _: f32,
        _: &engine_world::physics::QueryFilter,
    ) -> Option<engine_world::physics::Hit> {
        None
    }
}

#[test]
fn water_slaps_under_a_raft_and_underfoot_on_its_deck() {
    let mut app = app();
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Raft)));
    app.insert_resource(engine_world::physics::PhysicsQueries(std::sync::Arc::new(
        Raft,
    )));
    let ears = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 2.3, 0.0)))
        .id();
    let cues = |app: &mut App, frames: usize| {
        let mut n = Vec::new();
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name == "moorings")
                    .filter_map(|c| c.position),
            );
        }
        n
    };
    let heard = cues(&mut app, 120);
    // The water under the deck, underfoot, and at the raft's edges (about 6 m out).
    assert!(
        heard
            .iter()
            .any(|p| p.x.abs() < 1.0 && p.z.abs() < 1.0 && p.y < 0.6),
        "{heard:?}"
    );
    let edges: Vec<&DVec3> = heard
        .iter()
        .filter(|p| (p.x.abs() - 6.0).abs() < 2.5 || (p.z.abs() - 6.0).abs() < 2.5)
        .collect();
    assert!(!edges.is_empty(), "{heard:?}");
    // Swim far out into open water: nothing more starts, and what played fades away.
    *app.world.get_mut::<Transform>(ears).unwrap() = Transform::from_xyz(200.0, 0.5, 0.0);
    let far = cues(&mut app, 150);
    assert!(far.is_empty(), "{far:?}");
}

#[test]
fn boards_over_water_sound_hollow_and_boards_on_the_ground_do_not() {
    let mut app = app();
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Raft)));
    app.insert_resource(engine_world::physics::PhysicsQueries(std::sync::Arc::new(
        Raft,
    )));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 2.3, 0.0)));
    app.update();
    let wood = app
        .world
        .resource::<engine_world::SurfaceMaterials>()
        .id("wood");
    let step = |app: &mut App, at: DVec3| {
        app.world.write_message(engine_world::GroundContact {
            position: at,
            normal: Vec3::Y,
            size: [0.1, 0.27],
            yaw: 0.0,
            load_kg: 75.0,
            speed: 1.3,
            kind: engine_world::ContactKind::Foot,
            surface: wood,
            entity: None,
        });
        let mut boards = 0;
        for _ in 0..3 {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            boards += msgs
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("boards"))
                .count();
        }
        boards
    };
    // On the raft's deck, 0.6 m over the water.
    assert_eq!(step(&mut app, DVec3::new(1.0, 0.6, 0.5)), 1);
    // Off the raft: the foot is on no collider (planks laid on the ground in a game).
    assert_eq!(step(&mut app, DVec3::new(9.0, 0.6, 0.5)), 0);
}

#[test]
fn a_door_is_heard_opening_and_shutting_but_not_when_it_first_appears() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let door = app
        .world
        .spawn((
            engine_world::Portal {
                open: 1.0,
                ..Default::default()
            },
            Transform::from_xyz(3.0, 1.0, 0.0),
        ))
        .id();
    let doors = |app: &mut App, frames: usize| {
        let mut n = Vec::new();
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("door"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    // Already open when it appears: nothing.
    assert!(doors(&mut app, 5).is_empty());
    app.world
        .get_mut::<engine_world::Portal>(door)
        .unwrap()
        .open = 0.0;
    let shut = doors(&mut app, 3);
    assert!(
        shut.len() == 1 && shut[0].starts_with("door.shut"),
        "{shut:?}"
    );
    app.world
        .get_mut::<engine_world::Portal>(door)
        .unwrap()
        .open = 1.0;
    let open = doors(&mut app, 3);
    assert!(
        open.len() == 1 && open[0].starts_with("door.open"),
        "{open:?}"
    );
    // A window's shutters are not a door.
    app.world.spawn((
        engine_world::Portal {
            kind: engine_world::PortalKind::Window,
            ..Default::default()
        },
        Transform::from_xyz(-3.0, 1.0, 0.0),
    ));
    assert!(doors(&mut app, 3).is_empty());
}

#[test]
fn villagers_at_work_are_heard_on_their_blows() {
    use engine_world::animation::{AnimationEvent, AnimationParams};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let body = |app: &mut App, action: &str, x: f64| {
        let mut p = AnimationParams::default();
        p.set(action, 1.0);
        app.world.spawn((p, Transform::from_xyz(x, 0.0, 2.0))).id()
    };
    let smith = body(&mut app, "hammer", 4.0);
    // Sitting is not work.
    let sitter = body(&mut app, "sit", -2.0);
    let cues = |app: &mut App, frames: usize, strike: Option<Entity>| {
        let mut n = Vec::new();
        for f in 0..frames {
            if f == 0
                && let Some(e) = strike
            {
                app.world.write_message(AnimationEvent {
                    entity: e,
                    name: "strike".into(),
                    bone: Some("hand_r".into()),
                });
            }
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("work"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    // The animation keeps time: its strike is heard at once, and its beat isn't doubled.
    let first = cues(&mut app, 3, Some(smith));
    assert_eq!(first, vec!["work.hammer".to_string()], "{first:?}");
    // The sitter's strike event (a clip that isn't work) is not.
    assert!(cues(&mut app, 3, Some(sitter)).is_empty());
    // While the animation keeps time nothing else plays; when it stops sending, the smith
    // keeps the clip's own beat (1.1 s).
    let quiet = cues(&mut app, 60, None);
    assert!(quiet.is_empty(), "{quiet:?}");
    let own = cues(&mut app, 150, None);
    let n = own.iter().filter(|c| *c == "work.hammer").count();
    assert!((3..=6).contains(&n), "{own:?}");
}

#[test]
fn moves_are_heard_from_the_movement_modules_triggers() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let runner = app.world.spawn(Transform::from_xyz(3.0, 0.0, 0.0)).id();
    let heard = |app: &mut App, name: &str| {
        app.world.write_message(AnimationTrigger {
            entity: runner,
            name: name.into(),
        });
        let mut n = Vec::new();
        for _ in 0..2 {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("move"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    assert_eq!(heard(&mut app, "ledge_grab"), vec!["move.grab".to_string()]);
    assert_eq!(
        heard(&mut app, "hard_land"),
        vec!["move.hard_land".to_string()]
    );
    // Not a move (a combat clip's trigger).
    assert!(heard(&mut app, "attack_heavy").is_empty());
}

#[test]
fn spells_are_heard_in_flight_and_where_they_land() {
    use engine_world::magic::{SpellCue, SpellLook, SpellRole};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.world.spawn((
        SpellLook {
            look: "frost".into(),
            role: SpellRole::Bolt,
            ..Default::default()
        },
        Transform::from_xyz(6.0, 1.5, 0.0),
    ));
    let spells = |app: &mut App| {
        let mut n = Vec::new();
        for _ in 0..2 {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("spell"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    // The bolt in flight starts its loop once.
    assert_eq!(spells(&mut app), vec!["spell.frost".to_string()]);
    assert!(spells(&mut app).is_empty());
    app.world.write_message(SpellCue::Impact {
        at: DVec3::new(4.0, 0.0, 2.0),
        normal: Vec3::Y,
        look: "fire".into(),
        scale: 1.0,
        color: [1.0, 0.5, 0.2],
    });
    assert_eq!(spells(&mut app), vec!["spell.fire.impact".to_string()]);
}

#[test]
fn spell_aftermath_is_heard_once_and_repeated_beams_are_one_sound() {
    use engine_world::magic::{SpellCue, Statuses};
    use engine_world::{Douse, MindEffect, MindKind};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let body = app
        .world
        .spawn((Statuses::default(), Transform::from_xyz(4.0, 0.0, 0.0)))
        .id();
    let heard = |app: &mut App, frames: usize| {
        let mut n = Vec::new();
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("aftermath") || c.name.starts_with("spell"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    // First sighting is silent.
    assert!(heard(&mut app, 2).is_empty());
    app.world.get_mut::<Statuses>(body).unwrap().frozen = true;
    assert_eq!(heard(&mut app, 2), vec!["aftermath.frozen".to_string()]);
    app.world.get_mut::<Statuses>(body).unwrap().frozen = false;
    assert_eq!(heard(&mut app, 2), vec!["aftermath.shatter".to_string()]);
    app.world.write_message(Douse {
        at: DVec3::new(3.0, 0.5, 1.0),
        radius: 1.0,
        water_kg: 10.0,
        velocity: Vec3::ZERO,
        source: None,
    });
    app.world.write_message(MindEffect {
        target: body,
        kind: MindKind::Calm,
        secs: 3.0,
        source: None,
    });
    assert_eq!(
        heard(&mut app, 2),
        vec!["aftermath.douse".to_string(), "aftermath.calm".to_string()]
    );
    // A shocked body's sparks, a beam every few frames: one sound going on.
    let mut beams = Vec::new();
    for i in 0..12 {
        let k = i as f64 * 0.1;
        app.world.write_message(SpellCue::Beam {
            from: DVec3::new(4.0 + k * 0.1, 1.8, 0.0),
            to: DVec3::new(4.0, 0.5, 0.3),
            look: "storm".into(),
            width_m: 0.05,
            secs: 0.09,
        });
        beams.extend(heard(&mut app, 3));
    }
    assert_eq!(beams, vec!["spell.storm.beam".to_string()]);
}

#[test]
fn the_dance_has_its_music_and_the_inn_its_song_and_brawl() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let body = |app: &mut App, param: &str, x: f64, z: f64| {
        let mut p = AnimationParams::default();
        p.set(param, 1.0);
        app.world.spawn((p, Transform::from_xyz(x, 0.0, z))).id()
    };
    let cues = |app: &mut App, frames: usize| {
        let mut n: Vec<String> = Vec::new();
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(msgs.iter_current_update_messages().map(|c| c.name.clone()));
        }
        n
    };
    // A ring dancing round a piper 20 m off, with someone clapping.
    app.world.write_message(StoryEvent {
        kind: "dance".into(),
        ..Default::default()
    });
    let piper = body(&mut app, "pipe", 20.0, 0.0);
    let dancers: Vec<Entity> = (0..6)
        .map(|k| {
            body(
                &mut app,
                "dance",
                20.0 + 3.0 * (k as f64).cos(),
                3.0 * (k as f64).sin(),
            )
        })
        .collect();
    body(&mut app, "clap", 26.0, 0.0);
    let got = cues(&mut app, 10);
    assert_eq!(
        got.iter().filter(|c| *c == "merry.dance").count(),
        1,
        "{got:?}"
    );
    assert!(app.world.resource::<Audio>().voice_count() >= 1);
    // A song at a table far off is not heard; a brawl ring nearby is, with its blows.
    for k in 0..4 {
        body(&mut app, "sing", -200.0 + k as f64, 0.0);
    }
    let a = body(&mut app, "brawl", 2.0, -3.0);
    let b = body(&mut app, "brawl", 3.0, -3.0);
    for k in 0..3 {
        body(&mut app, "cheer", 2.5 + (k as f64 - 1.0) * 1.5, -5.0);
    }
    let got = cues(&mut app, 5);
    assert!(got.iter().any(|c| c == "merry.ring"), "{got:?}");
    assert!(!got.iter().any(|c| c == "merry.song"), "{got:?}");
    app.world.write_message(AnimationTrigger {
        entity: a,
        name: "punch".into(),
    });
    app.world.write_message(AnimationTrigger {
        entity: b,
        name: "flinch".into(),
    });
    app.world
        .get_mut::<AnimationParams>(b)
        .unwrap()
        .set("knocked_down", 1.0);
    let got = cues(&mut app, 3);
    assert!(got.iter().any(|c| c == "merry.fall"), "{got:?}");
    // The dance over: its music stops.
    app.world
        .get_mut::<AnimationParams>(piper)
        .unwrap()
        .set("pipe", 0.0);
    for e in dancers {
        app.world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set("dance", 0.0);
    }
    app.world.write_message(StoryEvent {
        kind: "dance_ends".into(),
        place: "town.green".into(),
        ..Default::default()
    });
    let got = cues(&mut app, 120);
    assert!(!got.iter().any(|c| c == "merry.dance"), "{got:?}");
    // And they clap the dance off, once.
    assert_eq!(
        got.iter().filter(|c| *c == "merry.applause").count(),
        1,
        "{got:?}"
    );
}

#[test]
fn a_towns_moments_are_heard_where_they_happen_and_not_too_far() {
    use engine_audio::{Happen, Happening};
    let mut app = app();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 30.0, 0.0),
    ));
    let heard = |app: &mut App| {
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        msgs.iter_current_update_messages()
            .filter(|c| c.name.starts_with("happen"))
            .map(|c| c.name.clone())
            .collect::<Vec<_>>()
    };
    let at = DVec3::new(20.0, 0.0, -20.0);
    for (what, name) in [
        (Happen::Built { size_m: 8.0 }, "happen.built"),
        (Happen::Paved, "happen.paved"),
        (Happen::Demolished { size_m: 12.0 }, "happen.demolished"),
        (
            Happen::Moored {
                steam: false,
                length_m: 30.0,
            },
            "happen.moored",
        ),
        (
            Happen::CastOff {
                steam: true,
                length_m: 56.0,
            },
            "happen.cast_off",
        ),
        (Happen::Launched { length_m: 44.0 }, "happen.launched"),
    ] {
        app.world.write_message(Happening { at, what });
        assert_eq!(heard(&mut app), vec![name.to_string()]);
    }
    // A house going up on the far side of the island is not heard.
    app.world.write_message(Happening {
        at: DVec3::new(800.0, 0.0, 0.0),
        what: Happen::Built { size_m: 8.0 },
    });
    assert!(heard(&mut app).is_empty());
}

#[test]
fn menu_sounds_play_unpositioned_and_a_burst_of_hovers_is_one() {
    use engine_audio::{Tone, UiSound};
    let mut app = app();
    let heard = |app: &mut App| {
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        msgs.iter_current_update_messages()
            .filter(|c| c.name.starts_with("ui."))
            .map(|c| (c.name.clone(), c.position.is_none(), c.loudness))
            .collect::<Vec<_>>()
    };
    app.world.write_message(UiSound::Click { alt: false });
    app.world.write_message(UiSound::Notify(Tone::Good));
    assert_eq!(
        heard(&mut app),
        vec![
            ("ui.click".to_string(), true, 0.0),
            ("ui.notify.good".to_string(), true, 0.0)
        ]
    );
    for _ in 0..5 {
        app.world.write_message(UiSound::Hover);
    }
    assert_eq!(heard(&mut app).len(), 1);
}

#[test]
fn the_pack_a_level_and_a_lock_are_heard_and_a_handful_taken_is_one() {
    use engine_audio::{Handled, Rise, Tumbler, UiSound};
    let mut app = app();
    let heard = |app: &mut App| {
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        msgs.iter_current_update_messages()
            .filter(|c| c.name.starts_with("ui."))
            .map(|c| c.name.clone())
            .collect::<Vec<_>>()
    };
    app.world.write_message(UiSound::Equip(Handled::of(
        "weapon",
        "One-handed blades",
        "arming_sword",
    )));
    app.world.write_message(UiSound::Rise(Rise::Level));
    app.world.write_message(UiSound::Lock(Tumbler::Set));
    assert_eq!(
        heard(&mut app),
        vec!["ui.equip.blade", "ui.rise.level", "ui.lock.set"]
    );
    // Everything taken from a chest at once: one handful.
    for _ in 0..6 {
        app.world.write_message(UiSound::Take(Handled::Herb));
    }
    assert_eq!(heard(&mut app), vec!["ui.take.herb"]);
}

#[test]
fn a_sale_and_a_pelting_are_heard_where_they_happen() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let buyer = app.world.spawn(Transform::from_xyz(1.0, 1.3, -1.0)).id();
    let stocks = app.world.spawn(Transform::from_xyz(-3.0, 1.0, -6.0)).id();
    app.world.write_message(StoryEvent {
        kind: "bought".into(),
        actor: Some(buyer),
        item: "bread".into(),
        amount: 2.0,
        ..Default::default()
    });
    app.world.write_message(StoryEvent {
        kind: "pelt".into(),
        actor: Some(buyer),
        target: Some(stocks),
        item: "rotten_egg".into(),
        amount: 1.0,
        ..Default::default()
    });
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let heard: Vec<(String, DVec3)> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("market") || c.name.starts_with("stocks"))
        .map(|c| (c.name.clone(), c.position.unwrap()))
        .collect();
    assert_eq!(heard.len(), 2);
    assert_eq!(heard[0].0, "market.paid");
    assert!((heard[0].1 - DVec3::new(1.0, 1.3, -1.0)).length() < 1e-6);
    assert_eq!(heard[1].0, "stocks.pelt.egg");
    assert!((heard[1].1 - DVec3::new(-3.0, 1.0, -6.0)).length() < 1e-6);
}

#[test]
fn a_game_of_tag_is_heard_and_the_one_caught_shrieks() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let it = app.world.spawn(Transform::from_xyz(2.0, 1.1, -6.0)).id();
    let caught = app.world.spawn(Transform::from_xyz(3.0, 1.1, -6.5)).id();
    app.world.write_message(StoryEvent {
        kind: "play".into(),
        target: Some(it),
        item: "tag".into(),
        amount: 2.0,
        ..Default::default()
    });
    app.world.write_message(StoryEvent {
        kind: "tagged".into(),
        actor: Some(it),
        target: Some(caught),
        item: "tag".into(),
        ..Default::default()
    });
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let heard: Vec<(String, DVec3)> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("play."))
        .map(|c| (c.name.clone(), c.position.unwrap()))
        .collect();
    assert!(heard.len() >= 2, "{heard:?}");
    assert_eq!(heard[0].0, "play.laugh");
    assert!((heard[0].1 - DVec3::new(2.0, 1.1, -6.0)).length() < 1e-6);
    assert_eq!(heard[1].0, "play.shriek");
    assert!((heard[1].1 - DVec3::new(3.0, 1.1, -6.5)).length() < 1e-6);
    // The children gone, the game is not heard again.
    app.world.despawn(it);
    app.world.despawn(caught);
    for _ in 0..3 {
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        assert!(
            !msgs
                .iter_current_update_messages()
                .any(|c| c.name.starts_with("play."))
        );
    }
}

#[test]
fn a_room_flashing_over_and_its_window_bursting_are_heard() {
    use engine_world::{Portal, PortalKind, Room, StoryEvent};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.world.spawn((
        Room {
            name: "lane.house.parlour".into(),
            ..Default::default()
        },
        Transform::from_xyz(0.0, 0.0, -10.0),
    ));
    let window = app
        .world
        .spawn((
            Portal {
                kind: PortalKind::Window,
                glass: 0.8,
                back: "lane.house.parlour".into(),
                ..Default::default()
            },
            Transform::from_xyz(1.0, 1.5, -8.0),
        ))
        .id();
    app.update();
    app.world.write_message(StoryEvent {
        kind: "room_flashover".into(),
        place: "lane.house.parlour".into(),
        ..Default::default()
    });
    {
        let mut p = app.world.get_mut::<Portal>(window).unwrap();
        p.open = 1.0;
        p.glass = 0.0;
    }
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let heard: Vec<(String, DVec3)> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("blaze."))
        .map(|c| (c.name.clone(), c.position.unwrap()))
        .collect();
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert_eq!(heard[0].0, "blaze.flashover");
    assert!((heard[0].1 - DVec3::new(0.0, 0.0, -10.0)).length() < 1e-6);
    assert_eq!(heard[1].0, "blaze.glass");
    assert!((heard[1].1 - DVec3::new(1.0, 1.5, -8.0)).length() < 1e-6);
}

#[test]
fn a_funeral_tolls_chants_and_the_coffin_is_lifted_once() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let priest = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(3.0, 1.6, -4.0),
        ))
        .id();
    let bearers: Vec<Entity> = (0..4)
        .map(|k| {
            app.world
                .spawn((
                    AnimationParams::default(),
                    Transform::from_xyz(-1.0 + 0.5 * k as f64, 1.6, -4.5),
                ))
                .id()
        })
        .collect();
    app.update();
    for kind in ["knell", "funeral"] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(priest),
            item: "miller_aldous".into(),
            ..Default::default()
        });
    }
    for b in &bearers {
        app.world.write_message(AnimationTrigger {
            entity: *b,
            name: "lift".into(),
        });
    }
    let mut heard = Vec::new();
    for _ in 0..2 {
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        heard.extend(
            msgs.iter_current_update_messages()
                .filter(|c| c.name.starts_with("funeral") || c.name == "bell")
                .map(|c| c.name.clone()),
        );
    }
    heard.sort();
    assert_eq!(heard, vec!["bell", "funeral.chant", "funeral.lift"]);
}

#[test]
fn a_gang_raised_and_its_leader_giving_up_are_heard_where_they_are() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let lookout = app.world.spawn(Transform::from_xyz(-10.0, 3.0, -12.0)).id();
    let leader = app.world.spawn(Transform::from_xyz(2.0, 1.2, -5.0)).id();
    for (kind, who) in [("raise", lookout), ("surrender", leader)] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            place: "burnt_mill".into(),
            ..Default::default()
        });
    }
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let heard: Vec<(String, DVec3)> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("alarm."))
        .map(|c| (c.name.clone(), c.position.unwrap()))
        .collect();
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert_eq!(heard[0].0, "alarm.raised");
    assert!((heard[0].1 - DVec3::new(-10.0, 3.0, -12.0)).length() < 1e-6);
    assert_eq!(heard[1].0, "alarm.surrender");
}

#[test]
fn the_player_going_down_is_heard_and_someone_far_off_is_not() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let player = app.world.spawn(Transform::from_xyz(0.0, 1.0, -3.0)).id();
    let other = app.world.spawn(Transform::from_xyz(40.0, 1.0, -3.0)).id();
    for who in [other, player] {
        app.world.write_message(StoryEvent {
            kind: "defeated".into(),
            target: Some(who),
            item: "outcome.robbed".into(),
            ..Default::default()
        });
    }
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let mut heard: Vec<String> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("daze."))
        .map(|c| c.name.clone())
        .collect();
    heard.sort();
    assert_eq!(heard, vec!["daze.down", "daze.fall"]);
}

#[test]
fn a_wedding_rings_one_peal_and_eight_guests_cheer_as_one() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.world.spawn((
        Name::new("Church of St Hild"),
        Transform::from_xyz(0.0, 0.0, -30.0),
    ));
    let bride = app.world.spawn(Transform::from_xyz(-0.5, 1.6, -4.0)).id();
    let groom = app.world.spawn(Transform::from_xyz(0.5, 1.7, -4.0)).id();
    let guests: Vec<Entity> = (0..8)
        .map(|k| {
            app.world
                .spawn(Transform::from_xyz(k as f64 - 4.0, 1.6, -2.0))
                .id()
        })
        .collect();
    app.world.write_message(StoryEvent {
        kind: "wedded".into(),
        actor: Some(groom),
        target: Some(bride),
        ..Default::default()
    });
    for g in &guests {
        app.world.write_message(AnimationTrigger {
            entity: *g,
            name: "cheer".into(),
        });
        app.world.write_message(StoryEvent {
            kind: "shower".into(),
            actor: Some(*g),
            target: Some(bride),
            item: "grain".into(),
            ..Default::default()
        });
    }
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let mut heard: Vec<String> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("wedding."))
        .map(|c| c.name.clone())
        .collect();
    heard.sort();
    assert_eq!(
        heard,
        vec!["wedding.cheer", "wedding.grain", "wedding.peal"]
    );
}

#[test]
fn a_companion_tuts_at_a_theft_once_and_one_far_off_is_not_heard() {
    use engine_world::StoryEvent;
    let mut app = app();
    let player = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let near = app
        .world
        .spawn((Name::new("Vessa Thorn"), Transform::from_xyz(1.0, 0.0, 0.5)))
        .id();
    let far = app.world.spawn(Transform::from_xyz(60.0, 0.0, 0.0)).id();
    // A theft told twice (as a take and as a crime), and a far member's wage.
    for (member, kind, deed, delta) in [
        (near, "approval", "theft", -6.0),
        (near, "approval", "theft", -6.0),
        (far, "wage_due", "", 10.0),
    ] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(player),
            target: Some(member),
            item: deed.into(),
            amount: delta,
            ..Default::default()
        });
    }
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let heard: Vec<String> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("companion."))
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(heard, vec!["companion.tuts"]);
}

#[test]
fn a_trip_is_heard_in_the_dark_and_robbers_break_cover_ahead() {
    use engine_world::StoryEvent;
    let mut app = app();
    let hero = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    for (kind, item) in [("travel", ""), ("waylaid", "robbers"), ("discover", "")] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(hero),
            place: "farm".into(),
            item: item.into(),
            amount: 3.0,
            ..Default::default()
        });
    }
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let mut heard: Vec<String> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("road."))
        .map(|c| c.name.clone())
        .collect();
    heard.sort();
    assert_eq!(heard, vec!["road.ambush", "road.arrived", "road.robbers"]);
}

#[test]
fn wash_day_is_heard_at_the_tub_and_on_the_line_until_it_comes_in() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut p = AnimationParams::default();
    p.set("wash", 1.0);
    let washer = app
        .world
        .spawn((p, Transform::from_xyz(2.0, 0.0, -3.0)))
        .id();
    app.world.write_message(StoryEvent {
        kind: "wash".into(),
        actor: Some(washer),
        place: "tub".into(),
        amount: 1.0,
        ..Default::default()
    });
    app.world.write_message(AnimationTrigger {
        entity: washer,
        name: "beat".into(),
    });
    app.world.write_message(StoryEvent {
        kind: "washing_out".into(),
        actor: Some(washer),
        place: "cottage".into(),
        amount: 3.0,
        ..Default::default()
    });
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let mut heard: Vec<String> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("laundry."))
        .map(|c| c.name.clone())
        .collect();
    heard.sort();
    assert_eq!(
        heard,
        vec!["laundry.beat", "laundry.line", "laundry.washing"]
    );
    let voices = app.world.resource::<Audio>().voice_count();
    app.world.write_message(StoryEvent {
        kind: "washing_in".into(),
        actor: Some(washer),
        place: "cottage".into(),
        amount: 3.0,
        ..Default::default()
    });
    app.world
        .get_mut::<AnimationParams>(washer)
        .unwrap()
        .set("wash", 0.0);
    for _ in 0..180 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().voice_count() < voices);
}

#[test]
fn a_ferryman_hauling_is_heard_until_he_stops() {
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut p = AnimationParams::default();
    p.set("haul", 1.0);
    let man = app
        .world
        .spawn((p, Transform::from_xyz(3.0, 0.5, 4.0)))
        .id();
    let mut cues = Vec::new();
    for _ in 0..3 {
        app.update();
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(
            msgs.iter_current_update_messages()
                .filter(|c| c.name.starts_with("ferry"))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(cues, vec!["ferry.haul".to_string()]);
    let voices = app.world.resource::<Audio>().voice_count();
    app.world
        .get_mut::<AnimationParams>(man)
        .unwrap()
        .set("haul", 0.0);
    for _ in 0..90 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().voice_count() < voices);
}

#[test]
fn a_picked_building_is_heard_close_up_once_and_then_falls_quiet() {
    use engine_audio::Inspect;
    use engine_world::{Building, BuildingUse};
    let mut app = app();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 300.0, 0.0),
    ));
    let bakery = app
        .world
        .spawn((
            Building {
                place: "brisk".into(),
                name: "Bakery".into(),
                use_: BuildingUse::Workshop,
                household: String::new(),
            },
            Transform::from_xyz(400.0, 0.0, 0.0),
        ))
        .id();
    let mut cues = Vec::new();
    let mut listen = |app: &mut App, frames: usize| {
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            cues.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("inspect."))
                    .map(|c| (c.name.clone(), c.position)),
            );
        }
    };
    app.world.write_message(Inspect { building: bakery });
    listen(&mut app, 2);
    // Picked again while it plays: nothing new.
    app.world.write_message(Inspect { building: bakery });
    listen(&mut app, 2);
    assert_eq!(cues, vec![("inspect.bakery".to_string(), None)]);
    let busy = app.world.resource::<Audio>().voice_count();
    assert!(busy > 0);
}

#[test]
fn a_fire_rings_the_alarm_and_burnt_out_brings_the_roof_down() {
    use engine_audio::{Smouldering, Trouble, TroubleKind};
    let mut app = app();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 30.0, 0.0),
    ));
    let house = app.world.spawn(Transform::from_xyz(15.0, 3.0, 5.0)).id();
    let mut names = Vec::new();
    let listen = |app: &mut App, frames: usize, names: &mut Vec<String>| {
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            names.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("trouble"))
                    .map(|c| c.name.clone()),
            );
        }
    };
    listen(&mut app, 2, &mut names);
    app.world.entity_mut(house).insert(Trouble {
        what: TroubleKind::Fire,
        level: 0.5,
        fought: false,
    });
    listen(&mut app, 3, &mut names);
    assert!(names.contains(&"trouble.fire".to_string()), "{names:?}");
    assert!(
        names.contains(&"trouble.fire.alarm".to_string()),
        "{names:?}"
    );
    names.clear();
    app.world
        .entity_mut(house)
        .remove::<Trouble>()
        .insert(Smouldering);
    listen(&mut app, 2, &mut names);
    assert_eq!(names, vec!["trouble.fire.collapse".to_string()]);
}

#[test]
fn a_fisher_is_heard_rowing_then_afloat_and_a_catch_is_heard_once() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.insert_resource(engine_world::Water(std::sync::Arc::new(Raft)));
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut p = AnimationParams::default();
    p.set("row", 1.0);
    let fisher = app
        .world
        .spawn((p, Transform::from_xyz(2.0, 0.5, 8.0)))
        .id();
    let mut names = Vec::new();
    let listen = |app: &mut App, frames: usize, names: &mut Vec<String>| {
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            names.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("boat."))
                    .map(|c| c.name.clone()),
            );
        }
    };
    listen(&mut app, 3, &mut names);
    assert_eq!(names, vec!["boat.row".to_string()]);
    names.clear();
    {
        let mut p = app.world.get_mut::<AnimationParams>(fisher).unwrap();
        p.set("row", 0.0);
        p.set("fish", 1.0);
    }
    app.world.write_message(AnimationTrigger {
        entity: fisher,
        name: "reel".into(),
    });
    app.world.write_message(StoryEvent {
        kind: "catch".into(),
        actor: Some(fisher),
        target: None,
        item: "fish".into(),
        place: "boat".into(),
        amount: 1.0,
    });
    listen(&mut app, 3, &mut names);
    names.sort();
    assert_eq!(
        names,
        vec![
            "boat.afloat".to_string(),
            "boat.catch".to_string(),
            "boat.reel".to_string()
        ]
    );
}

#[test]
fn a_sword_made_at_the_anvil_and_herbs_picked_are_heard_where_they_are_done() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let smith = app.world.spawn(Transform::from_xyz(1.0, 1.0, 1.0)).id();
    for (kind, item) in [
        ("craft", "arming_sword"),
        ("gather", "woundwort"),
        ("waterside", "fish"),
    ] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(smith),
            item: item.into(),
            amount: 1.0,
            ..Default::default()
        });
    }
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let heard: Vec<_> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("craft."))
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(
        heard,
        vec!["craft.blade".to_string(), "craft.herb".to_string()]
    );
}

#[test]
fn a_hunt_is_heard_where_they_look_and_in_the_hidden_players_heart_until_they_give_up() {
    use engine_world::{SpotKind, StoryEvent, UseSpot};
    let mut app = app();
    let thief = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.0, 0.0)))
        .id();
    app.world.spawn((
        UseSpot {
            kind: SpotKind::Other("hide".into()),
            ..Default::default()
        },
        Transform::from_xyz(6.0, 0.0, -4.0),
    ));
    let searcher = app.world.spawn(Transform::from_xyz(20.0, 0.0, 0.0)).id();
    app.world.write_message(StoryEvent {
        kind: "hunt".into(),
        actor: Some(thief),
        target: Some(searcher),
        item: "theft".into(),
        ..Default::default()
    });
    let mut cues = Vec::new();
    let take = |app: &mut App, cues: &mut Vec<String>| {
        let msgs = app.world.resource::<Messages<AudioCue>>();
        cues.extend(
            msgs.iter_current_update_messages()
                .filter(|c| c.name.starts_with("hunt."))
                .map(|c| c.name.clone()),
        );
    };
    app.update();
    take(&mut app, &mut cues);
    assert_eq!(cues, vec!["hunt.hidden".to_string()]);
    // Running to the hay pile is not looking; standing at it is.
    for f in 0..30 {
        let x = 20.0 - 14.0 * (f as f64 / 29.0);
        app.world
            .get_mut::<Transform>(searcher)
            .unwrap()
            .translation = DVec3::new(x, 0.0, -4.0 * (f as f64 / 29.0));
        app.update();
        take(&mut app, &mut cues);
    }
    assert_eq!(cues.len(), 1, "{cues:?}");
    for _ in 0..30 {
        app.update();
        take(&mut app, &mut cues);
    }
    assert_eq!(
        cues,
        vec!["hunt.hidden".to_string(), "hunt.prod".to_string()]
    );
    // They got away: the heart slows and stops.
    let voices = app.world.resource::<Audio>().voice_count();
    app.world.write_message(StoryEvent {
        kind: "lost".into(),
        actor: Some(thief),
        item: "theft".into(),
        ..Default::default()
    });
    for _ in 0..300 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().voice_count() < voices);
}

#[test]
fn wolves_snarl_while_they_bare_their_teeth_rush_in_and_yelp_as_they_break_off() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger, BodyRequest};
    let mut app = app();
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let mut p = AnimationParams::default();
    p.set("snarl", 1.0);
    let wolf = app
        .world
        .spawn((
            p,
            BodyRequest::new("wolf"),
            Transform::from_xyz(9.0, 0.0, 0.0),
        ))
        .id();
    // One far off out of earshot is not heard.
    let mut p = AnimationParams::default();
    p.set("snarl", 1.0);
    app.world.spawn((
        p,
        BodyRequest::new("wolf"),
        Transform::from_xyz(300.0, 0.0, 0.0),
    ));
    app.world.write_message(StoryEvent {
        kind: "wolves_circle".into(),
        actor: Some(wolf),
        target: Some(you),
        amount: 1.0,
        ..Default::default()
    });
    app.world.write_message(AnimationTrigger {
        entity: wolf,
        name: "rush".into(),
    });
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let mut heard: Vec<String> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("wolves."))
        .map(|c| c.name.clone())
        .collect();
    heard.sort();
    assert_eq!(heard, vec!["wolves.heart", "wolves.rush", "wolves.snarl"]);
    app.world.write_message(StoryEvent {
        kind: "wolves_gone".into(),
        actor: Some(wolf),
        target: Some(you),
        item: "hurt".into(),
        amount: 1.0,
        ..Default::default()
    });
    app.world
        .get_mut::<AnimationParams>(wolf)
        .unwrap()
        .set("snarl", 0.0);
    app.update();
    let msgs = app.world.resource::<Messages<AudioCue>>();
    let heard: Vec<String> = msgs
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("wolves."))
        .map(|c| c.name.clone())
        .collect();
    assert_eq!(heard, vec!["wolves.yelp"]);
    let voices = app.world.resource::<Audio>().voice_count();
    for _ in 0..300 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().voice_count() < voices);
}

#[test]
fn the_crier_rings_unrolls_the_paper_and_the_crowd_answers_the_news() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut p = AnimationParams::default();
    p.set("bell", 1.0);
    let crier = app
        .world
        .spawn((p, Transform::from_xyz(6.0, 0.0, 0.0)))
        .id();
    app.update();
    let heard = |app: &App, of: &str| -> Vec<String> {
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with(of))
            .map(|c| c.name.clone())
            .collect()
    };
    assert_eq!(heard(&app, "crier."), vec!["crier.bell"]);
    // Rung on, not again.
    app.update();
    assert!(heard(&app, "crier.").is_empty());
    let voices = app.world.resource::<Audio>().voice_count();
    app.world
        .get_mut::<AnimationParams>(crier)
        .unwrap()
        .set("bell", 0.0);
    app.world.write_message(AnimationTrigger {
        entity: crier,
        name: "unroll".into(),
    });
    for item in ["theft:purse", "all_well"] {
        app.world.write_message(StoryEvent {
            kind: "proclaim".into(),
            actor: Some(crier),
            item: item.into(),
            amount: 6.0,
            ..Default::default()
        });
    }
    app.update();
    let mut got = heard(&app, "crier.");
    got.dedup();
    assert_eq!(got[0], "crier.paper");
    // A grumble at the theft (voices, or the recorded crowd), a word or two; nothing at
    // "All's well".
    assert!(got.iter().any(|n| n == "crier.remark"), "{got:?}");
    assert!(
        got.iter().any(|n| n == "crier.voice" || n == "crier.crowd"),
        "{got:?}"
    );
    assert!(got.len() <= 8, "{got:?}");
    for _ in 0..400 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().voice_count() < voices);
}

#[test]
fn a_field_is_heard_reaped_bound_and_its_harvest_home_cheered() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut p = AnimationParams::default();
    p.set("reap", 1.0);
    let reaper = app
        .world
        .spawn((p, Transform::from_xyz(5.0, 0.0, 0.0)))
        .id();
    let mut p = AnimationParams::default();
    p.set("sow", 1.0);
    // A sower out of earshot is not heard.
    app.world.spawn((p, Transform::from_xyz(200.0, 0.0, 0.0)));
    let binder = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(4.0, 0.0, 3.0),
        ))
        .id();
    app.world.write_message(AnimationTrigger {
        entity: binder,
        name: "bind".into(),
    });
    app.update();
    let heard = |app: &App| -> Vec<String> {
        let mut h: Vec<String> = app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("field."))
            .map(|c| c.name.clone())
            .collect();
        h.sort();
        h.dedup();
        h
    };
    assert_eq!(heard(&app), vec!["field.bind", "field.reap"]);
    app.update();
    assert!(heard(&app).is_empty(), "one voice a reaper");
    // The step on: the reaper stops; the field done.
    app.world
        .get_mut::<AnimationParams>(reaper)
        .unwrap()
        .set("reap", 0.0);
    app.world.write_message(StoryEvent {
        kind: "stook".into(),
        place: "town.field".into(),
        amount: 1.0,
        ..Default::default()
    });
    app.world.write_message(StoryEvent {
        kind: "harvest_home".into(),
        place: "town.field".into(),
        amount: 1.0,
        ..Default::default()
    });
    app.update();
    assert_eq!(heard(&app), vec!["field.harvest_home", "field.stook"]);
    let voices = app.world.resource::<Audio>().voice_count();
    for _ in 0..400 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().voice_count() < voices);
}

#[test]
fn in_disguise_the_player_holds_their_breath_under_a_look_and_gasps_when_seen_through() {
    use engine_world::StoryEvent;
    let mut app = app();
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let watchman = app.world.spawn(Transform::from_xyz(4.0, 0.0, 0.0)).id();
    let heard = |app: &App| -> Vec<String> {
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("disguise."))
            .map(|c| c.name.clone())
            .collect()
    };
    let say = |app: &mut App, kind: &str, actor: Entity| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target: Some(watchman),
            item: "guard".into(),
            ..Default::default()
        });
    };
    // Someone else under a look far off is not the player.
    let other = app.world.spawn(Transform::from_xyz(60.0, 0.0, 0.0)).id();
    say(&mut app, "suspicious", other);
    say(&mut app, "suspicious", you);
    app.update();
    assert_eq!(heard(&app), vec!["disguise.suspicious"]);
    say(&mut app, "suspicious", you);
    app.update();
    assert!(heard(&app).is_empty(), "one heart for a look");
    say(&mut app, "talked_past", you);
    app.update();
    assert_eq!(heard(&app), vec!["disguise.talked_past"]);
    say(&mut app, "unmasked", you);
    say(&mut app, "disguise_blown", you);
    app.update();
    assert_eq!(heard(&app), vec!["disguise.seen_through"]);
    let voices = app.world.resource::<Audio>().voice_count();
    for _ in 0..600 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().voice_count() < voices);
}

#[test]
fn water_is_drawn_at_the_well_carried_sloshing_home_and_set_down() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let heard = |app: &App| -> Vec<String> {
        let mut h: Vec<String> = app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("well."))
            .map(|c| c.name.clone())
            .collect();
        h.sort();
        h.dedup();
        h
    };
    // One draws at the well; one dips at the water's edge.
    let mut p = AnimationParams::default();
    p.set("draw", 1.0);
    let drawer = app
        .world
        .spawn((p, Transform::from_xyz(4.0, 0.0, 0.0)))
        .id();
    let mut p = AnimationParams::default();
    p.set("dip", 1.0);
    let dipper = app
        .world
        .spawn((p, Transform::from_xyz(-5.0, 0.0, 2.0)))
        .id();
    app.world.write_message(AnimationTrigger {
        entity: drawer,
        name: "wind".into(),
    });
    app.update();
    assert_eq!(heard(&app), vec!["well.dip", "well.draw"]);
    app.update();
    assert!(heard(&app).is_empty(), "one dip a dip");
    // Called away mid-draw: the draw is let go.
    let voices = app.world.resource::<Audio>().voice_count();
    app.world
        .get_mut::<AnimationParams>(drawer)
        .unwrap()
        .set("draw", 0.0);
    for _ in 0..60 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().voice_count() < voices);
    // Carrying home: a slosh as they walk, none standing.
    {
        let mut p = app.world.get_mut::<AnimationParams>(dipper).unwrap();
        p.set("dip", 0.0);
        p.set("carry_water", 1.0);
    }
    let mut sloshes = 0;
    for f in 0..120 {
        if f >= 60 {
            app.world
                .get_mut::<Transform>(dipper)
                .unwrap()
                .translation
                .x += 1.1 / 60.0;
        }
        app.update();
        let n = heard(&app).iter().filter(|c| *c == "well.slosh").count();
        assert!(f >= 60 || n == 0, "a slosh standing still");
        sloshes += n;
    }
    assert!((1..=2).contains(&sloshes), "{sloshes} sloshes in 1.1 m");
    app.world.write_message(AnimationTrigger {
        entity: dipper,
        name: "set_down_pails".into(),
    });
    app.update();
    assert_eq!(heard(&app), vec!["well.set_down"]);
}

#[test]
fn a_wedding_feast_has_its_music_talk_and_calls_and_one_far_off_is_not_heard() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(3.0, 0.0, 0.0)).id();
    let far = app.world.spawn(Transform::from_xyz(300.0, 0.0, 0.0)).id();
    for who in [near, far] {
        app.world.write_message(StoryEvent {
            kind: "feast".into(),
            actor: Some(who),
            place: "town.green".into(),
            amount: 14.0,
            ..Default::default()
        });
    }
    app.update();
    let mut heard: Vec<String> = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("wedding."))
        .map(|c| c.name.clone())
        .collect();
    heard.sort();
    heard.dedup();
    assert_eq!(
        heard,
        vec!["wedding.feast", "wedding.feast_call", "wedding.feast_music"]
    );
    let calls = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .filter(|c| c.name == "wedding.feast_call")
        .count();
    assert_eq!(calls, 4);
}

#[test]
fn your_home_is_heard_bought_built_and_furnished_but_not_a_strangers() {
    use engine_world::StoryEvent;
    let mut app = app();
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let stranger = app.world.spawn(Transform::from_xyz(90.0, 0.0, 0.0)).id();
    for (who, kind, amount, item) in [
        (you, "home_bought", 800.0, ""),
        (you, "home_built", 2.0, ""),
        (you, "furnished", 0.0, "chest"),
        (stranger, "home_built", 1.0, ""),
    ] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            place: "old_paddock".into(),
            item: item.into(),
            amount,
            ..Default::default()
        });
    }
    app.update();
    let mut heard: Vec<String> = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .filter(|c| c.name.starts_with("home."))
        .map(|c| c.name.clone())
        .collect();
    heard.sort();
    assert_eq!(heard, vec!["home.bought", "home.built", "home.furnished"]);
}

#[test]
fn coming_round_robbed_is_heard_by_you_only() {
    use engine_world::StoryEvent;
    let mut app = app();
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let other = app.world.spawn(Transform::from_xyz(80.0, 0.0, 0.0)).id();
    for who in [you, other] {
        app.world.write_message(StoryEvent {
            kind: "robbed".into(),
            target: Some(who),
            amount: 12.0,
            ..Default::default()
        });
    }
    app.update();
    let n = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .filter(|c| c.name == "daze.robbed")
        .count();
    assert_eq!(n, 1);
}

#[test]
fn woken_sleeping_rough_is_heard_by_you_only() {
    use engine_world::StoryEvent;
    let mut app = app();
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let other = app.world.spawn(Transform::from_xyz(80.0, 0.0, 0.0)).id();
    for who in [you, other] {
        app.world.write_message(StoryEvent {
            kind: "woken".into(),
            actor: Some(who),
            item: "wolves".into(),
            amount: 4.0,
            ..Default::default()
        });
    }
    app.update();
    let n = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .filter(|c| c.name == "daze.woken")
        .count();
    assert_eq!(n, 1);
}

#[test]
fn the_night_watch_swings_its_lantern_rings_the_hour_and_a_sleeper_unbolts_its_door() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut lantern = AnimationParams::default();
    lantern.set("lantern", 1.0);
    let watchman = app
        .world
        .spawn((lantern, Transform::from_xyz(-6.0, 0.0, -3.0)))
        .id();
    let bed = DVec3::new(5.0, 0.0, 2.0);
    let sleeper = app.world.spawn(Transform::from_translation(bed)).id();
    let far = app.world.spawn(Transform::from_xyz(90.0, 0.0, 0.0)).id();
    let mut heard: Vec<String> = Vec::new();
    for f in 0..240 {
        let t = f as f64 / 30.0;
        // The watchman walks up at 1.2 m/s; the sleeper goes to its door from 2 s to 4 s.
        app.world
            .get_mut::<Transform>(watchman)
            .unwrap()
            .translation = DVec3::new(-6.0 + 1.2 * t.min(4.0), 0.0, -3.0);
        let to_door = ((t - 2.0) / 2.0).clamp(0.0, 1.0);
        app.world.get_mut::<Transform>(sleeper).unwrap().translation =
            bed + DVec3::new(-2.0, 0.0, -1.0) * to_door;
        if f == 15 {
            for (kind, who) in [
                ("hour", watchman),
                ("challenge", watchman),
                ("roused", sleeper),
                ("roused", far),
            ] {
                app.world.write_message(StoryEvent {
                    kind: kind.into(),
                    target: Some(who),
                    amount: 22.0,
                    ..Default::default()
                });
            }
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("watch."))
                .map(|c| c.name.clone()),
        );
    }
    let count = |n: &str| heard.iter().filter(|h| *h == n).count();
    assert_eq!(count("watch.lantern"), 1, "{heard:?}");
    assert_eq!(count("watch.bell"), 1, "{heard:?}");
    assert_eq!(count("watch.staff"), 1, "{heard:?}");
    // The near sleeper only, its door opened once it reached it.
    assert_eq!(count("watch.woken"), 1, "{heard:?}");
    assert_eq!(count("watch.unbolt"), 1, "{heard:?}");
    assert_eq!(count("watch.door_open"), 1, "{heard:?}");
    assert_eq!(count("watch.door_shut"), 0, "{heard:?}");
}

#[test]
fn sleepers_abed_are_heard_breathing_the_nearest_few_and_stop_when_they_wake() {
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut abed = Vec::new();
    for k in 0..5 {
        let mut p = AnimationParams::default();
        p.set("sleep", 1.0);
        abed.push(
            app.world
                .spawn((p, Transform::from_xyz(3.0 + k as f64 * 2.0, 0.6, 2.0)))
                .id(),
        );
    }
    // One far off, one up and about.
    let mut p = AnimationParams::default();
    p.set("sleep", 1.0);
    app.world.spawn((p, Transform::from_xyz(60.0, 0.6, 0.0)));
    app.world.spawn((
        AnimationParams::default(),
        Transform::from_xyz(1.0, 0.0, 1.0),
    ));
    let heard = |app: &mut App| {
        app.update();
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("sleep."))
            .count()
    };
    assert_eq!(heard(&mut app), engine_audio::sleepers::MOST_SLEEPERS);
    assert_eq!(heard(&mut app), 0, "each keeps its voice");
    // The nearest wakes: the next one along is heard in its place.
    app.world
        .get_mut::<AnimationParams>(abed[0])
        .unwrap()
        .set("sleep", 0.0);
    assert_eq!(heard(&mut app), 1);
}

#[test]
fn the_priest_chants_mass_with_the_benches_full_and_only_in_a_church() {
    use engine_world::Room;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 6.0)));
    app.world.spawn((
        Room {
            reverb_s: 2.4,
            ..Room::new("valley.church.nave", Vec3::new(4.0, 4.0, 10.0))
        },
        Transform::from_xyz(0.0, 4.0, 0.0),
    ));
    let posed = |name: &str| {
        let mut p = AnimationParams::default();
        p.set(name, 1.0);
        p
    };
    // A priest praying out in a field is no service.
    app.world
        .spawn((posed("pray"), Transform::from_xyz(30.0, 0.0, 0.0)));
    let priest = app
        .world
        .spawn((posed("pray"), Transform::from_xyz(0.0, 0.0, -8.0)))
        .id();
    let heard = |app: &mut App| -> Vec<String> {
        app.update();
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("worship."))
            .map(|c| c.name.clone())
            .collect()
    };
    // Alone: the hours.
    assert_eq!(heard(&mut app), vec!["worship.hours"]);
    // The benches fill: mass, with the congregation and their answer.
    for k in 0..4 {
        app.world.spawn((
            posed("sit"),
            Transform::from_xyz(-2.0 + k as f64, 0.5, -2.0),
        ));
    }
    let mut got = heard(&mut app);
    got.sort();
    assert_eq!(
        got,
        vec!["worship.amen", "worship.congregation", "worship.mass"]
    );
    // The priest leaves the altar: nothing new.
    app.world
        .get_mut::<AnimationParams>(priest)
        .unwrap()
        .set("pray", 0.0);
    assert!(heard(&mut app).is_empty());
}

#[test]
fn a_household_at_table_is_heard_eating_and_saying_grace_but_not_in_church_or_far_off() {
    use engine_world::Room;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 6.0)));
    for (name, x) in [("village.cottage.hall", 0.0), ("village.church.nave", 14.0)] {
        app.world.spawn((
            Room::new(name, Vec3::new(3.0, 1.5, 2.5)),
            Transform::from_xyz(x, 1.5, 0.0),
        ));
    }
    let posed = |name: &str| {
        let mut p = AnimationParams::default();
        p.set(name, 1.0);
        p
    };
    // Folk on the church's benches and someone sitting out in the field are no meal.
    for x in [13.0, 15.0] {
        app.world
            .spawn((posed("sit"), Transform::from_xyz(x, 0.5, 0.0)));
    }
    app.world
        .spawn((posed("sit"), Transform::from_xyz(-30.0, 0.5, 0.0)));
    let heard = |app: &mut App| -> Vec<String> {
        app.update();
        let mut got: Vec<String> = app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("table."))
            .map(|c| c.name.clone())
            .collect();
        got.sort();
        got
    };
    assert!(heard(&mut app).is_empty());
    // The household sits down: the meal, and grace.
    let diners: Vec<Entity> = (0..3)
        .map(|k| {
            app.world
                .spawn((posed("sit"), Transform::from_xyz(-1.0 + k as f64, 0.5, 0.0)))
                .id()
        })
        .collect();
    assert_eq!(heard(&mut app), vec!["table.grace", "table.meal"]);
    assert!(heard(&mut app).is_empty(), "one meal at a time");
    // They get up: nothing more.
    for d in diners {
        app.world
            .get_mut::<AnimationParams>(d)
            .unwrap()
            .set("sit", 0.0);
    }
    assert!(heard(&mut app).is_empty());
}

#[test]
fn a_docker_is_heard_lifting_carrying_and_setting_down_each_load() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let heard = |app: &mut App| -> Vec<String> {
        app.update();
        let mut h: Vec<String> = app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("haul."))
            .map(|c| c.name.clone())
            .collect();
        h.sort();
        h
    };
    let docker = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-3.0, 0.0, 2.0),
        ))
        .id();
    // One far down the quay is not heard.
    let far = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(60.0, 0.0, 0.0),
        ))
        .id();
    for who in [docker, far] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: "lift_load".into(),
        });
    }
    assert_eq!(heard(&mut app), vec!["haul.lift"]);
    // The sack comes up onto the shoulder.
    {
        let mut p = app.world.get_mut::<AnimationParams>(docker).unwrap();
        p.set("carry_load", 1.0);
        p.set("carry_sack", 1.0);
    }
    assert_eq!(heard(&mut app), vec!["haul.up.sack"]);
    assert!(heard(&mut app).is_empty(), "standing still, no steps");
    // Carried: a step heard every other stride.
    let mut steps = 0;
    for _ in 0..180 {
        app.world
            .get_mut::<Transform>(docker)
            .unwrap()
            .translation
            .x += 1.2 / 60.0;
        steps += heard(&mut app).iter().filter(|c| *c == "haul.step").count();
    }
    assert!((2..=3).contains(&steps), "steps {steps}");
    // Set down.
    app.world.write_message(AnimationTrigger {
        entity: docker,
        name: "set_down_load".into(),
    });
    assert_eq!(heard(&mut app), vec!["haul.down"]);
}

#[test]
fn climbing_faces_and_walking_lines_are_heard() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 3.0)));
    let climber = app.world.spawn(Transform::from_xyz(0.0, 2.0, 0.0)).id();
    let heard = |app: &mut App, name: &str| -> Vec<String> {
        app.world.write_message(AnimationTrigger {
            entity: climber,
            name: name.into(),
        });
        app.update();
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("move."))
            .map(|c| c.name.clone())
            .collect()
    };
    for (name, cue) in [
        ("pick", "move.ice"),
        ("crampon", "move.ice"),
        ("hold", "move.rock"),
        ("foothold", "move.rock"),
        ("line_step", "move.line"),
        ("step_down", "move.land"),
        ("perfect", "move.perfect"),
    ] {
        assert_eq!(heard(&mut app, name), vec![cue.to_string()], "{name}");
    }
}

#[test]
fn a_zip_line_ride_whines_until_let_go_and_a_ladder_knocks_rung_by_rung() {
    use engine_world::LocomotionState;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 3.0)));
    let runner = app
        .world
        .spawn((
            LocomotionState::default(),
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, 0.0),
        ))
        .id();
    let heard = |app: &mut App| -> Vec<String> {
        app.update();
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("move."))
            .map(|c| c.name.clone())
            .collect()
    };
    app.world
        .get_mut::<AnimationParams>(runner)
        .unwrap()
        .set("zipline", 1.0);
    assert_eq!(heard(&mut app), vec!["move.zip_ride"]);
    assert!(heard(&mut app).is_empty(), "one ride");
    let voices = app.world.resource::<Audio>().voice_count();
    app.world
        .get_mut::<AnimationParams>(runner)
        .unwrap()
        .set("zipline", 0.0);
    for _ in 0..30 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().voice_count() < voices);
    // Up a ladder, 1.5 m: five rungs.
    app.world
        .get_mut::<AnimationParams>(runner)
        .unwrap()
        .set("ladder", 1.0);
    let mut rungs = 0;
    for _ in 0..120 {
        app.world
            .get_mut::<Transform>(runner)
            .unwrap()
            .translation
            .y += 1.5 / 120.0;
        rungs += heard(&mut app).iter().filter(|c| *c == "move.rung").count();
    }
    assert!((4..=5).contains(&rungs), "rungs {rungs}");
    // A villager down a ladder (NPC AI's `climb`, no locomotion of its own): the same rungs.
    app.world
        .get_mut::<AnimationParams>(runner)
        .unwrap()
        .set("ladder", 0.0);
    let villager = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(1.0, 3.0, 0.0),
        ))
        .id();
    app.update();
    app.world
        .get_mut::<AnimationParams>(villager)
        .unwrap()
        .set("climb", 1.0);
    let mut rungs = 0;
    for _ in 0..120 {
        app.world
            .get_mut::<Transform>(villager)
            .unwrap()
            .translation
            .y -= 1.5 / 120.0;
        rungs += heard(&mut app).iter().filter(|c| *c == "move.rung").count();
    }
    assert!((4..=5).contains(&rungs), "villager's rungs {rungs}");
}

#[test]
fn the_lamplighter_is_heard_lighting_and_putting_out_each_lamp_up_at_its_lantern() {
    use engine_world::animation::AnimationTrigger;
    use engine_world::{SpotKind, UseSpot};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let heard = |app: &mut App| -> Vec<(String, DVec3)> {
        app.update();
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("lamp."))
            .map(|c| (c.name.clone(), c.position.unwrap_or_default()))
            .collect()
    };
    app.world.spawn((
        UseSpot {
            kind: SpotKind::Other("lamp".into()),
            action: "post".into(),
            ..Default::default()
        },
        Transform::from_xyz(2.0, 0.0, 4.0),
    ));
    let lighter = app.world.spawn(Transform::from_xyz(2.0, 0.0, 3.4)).id();
    // One lighting a lamp far down the street is not heard.
    let far = app.world.spawn(Transform::from_xyz(80.0, 0.0, 0.0)).id();
    for who in [lighter, far] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: "light_lamp".into(),
        });
    }
    let h = heard(&mut app);
    assert_eq!(h.len(), 1, "{h:?}");
    assert_eq!(h[0].0, "lamp.light");
    // Up at the lantern over the post, not at the lamplighter's feet.
    assert!(
        (h[0].1 - DVec3::new(2.0, 2.75, 4.0)).length() < 0.01,
        "{:?}",
        h[0].1
    );
    // At dawn, put out.
    app.world.write_message(AnimationTrigger {
        entity: lighter,
        name: "snuff_lamp".into(),
    });
    assert_eq!(heard(&mut app)[0].0, "lamp.snuff");
    // Not with the lamp sounds off.
    app.world.resource_mut::<AudioSettings>().lamps = false;
    app.world.write_message(AnimationTrigger {
        entity: lighter,
        name: "light_lamp".into(),
    });
    assert!(heard(&mut app).is_empty());
}

#[test]
fn a_barge_is_heard_tying_up_lying_alongside_and_casting_off() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let heard = |app: &mut App, frames: usize| -> Vec<String> {
        let mut h = Vec::new();
        for _ in 0..frames {
            app.update();
            h.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("barge."))
                    .map(|c| c.name.clone()),
            );
        }
        h.sort();
        h
    };
    // One lying at a landing when the town is first heard: no coming in, but heard alongside.
    let early = app
        .world
        .spawn((Name::new("barge"), Transform::from_xyz(-6.0, -0.85, 3.0)))
        .id();
    assert_eq!(heard(&mut app, 30), vec!["barge.alongside"]);
    // A barge comes in.
    let barge = app
        .world
        .spawn((Name::new("barge"), Transform::from_xyz(4.0, -0.85, 3.0)))
        .id();
    assert_eq!(heard(&mut app, 30), vec!["barge.alongside", "barge.in"]);
    // One at a quay across the town is not heard.
    app.world
        .spawn((Name::new("barge"), Transform::from_xyz(200.0, -0.85, 3.0)));
    assert!(heard(&mut app, 10).is_empty());
    // Emptied, it casts off.
    app.world.despawn(barge);
    assert_eq!(heard(&mut app, 5), vec!["barge.cast_off"]);
    // Not with the barge sounds off.
    app.world.resource_mut::<AudioSettings>().barges = false;
    app.world.despawn(early);
    assert!(heard(&mut app, 5).is_empty());
}

#[test]
fn sneaking_past_a_villager_is_heard_in_the_players_heart_until_it_gives_up_or_sees_them() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.0, 0.0)));
    let heard = |app: &mut App| -> Vec<String> {
        app.update();
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("sneak."))
            .map(|c| c.name.clone())
            .collect()
    };
    let player = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    let someone_else = app.world.spawn(Transform::from_xyz(60.0, 0.0, 0.0)).id();
    let villager = app.world.spawn(Transform::from_xyz(-6.0, 0.0, 6.0)).id();
    let say = |app: &mut App, kind: &str, actor: Entity| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target: Some(villager),
            item: "sight".into(),
            ..Default::default()
        });
    };
    // Curious about someone across town: not the player's.
    say(&mut app, "curious", someone_else);
    assert!(heard(&mut app).is_empty());
    // About the player: the heart.
    say(&mut app, "curious", player);
    assert_eq!(heard(&mut app), vec!["sneak.watched"]);
    say(&mut app, "search", player);
    assert!(heard(&mut app).is_empty(), "the same heart, tighter");
    // It gives up: the breath let out.
    say(&mut app, "gave_up", player);
    assert_eq!(heard(&mut app), vec!["sneak.slipped_by"]);
    // Known at a glance, never stared at: no scare.
    say(&mut app, "noticed", player);
    assert!(heard(&mut app).is_empty());
    // Stared at, then made out: the gasp.
    say(&mut app, "curious", player);
    assert_eq!(heard(&mut app), vec!["sneak.watched"]);
    say(&mut app, "noticed", player);
    assert_eq!(heard(&mut app), vec!["sneak.seen"]);
    assert!(heard(&mut app).is_empty());
}

#[test]
fn the_players_lantern_is_heard_brought_out_swinging_at_a_walk_and_put_away() {
    let mut app = app();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.7, -3.0),
    ));
    let heard = |app: &mut App, frames: usize, walk: Option<Entity>| -> Vec<String> {
        let mut h = Vec::new();
        for _ in 0..frames {
            if let Some(e) = walk {
                app.world.get_mut::<Transform>(e).unwrap().translation.x += 1.3 / 60.0;
            }
            app.update();
            h.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("lantern."))
                    .map(|c| c.name.clone()),
            );
        }
        h
    };
    // Dark: brought out of the pack and lit, in the player's hand.
    let lantern = app
        .world
        .spawn((
            Name::new("Carried lantern"),
            Transform::from_xyz(-0.3, 0.75, 0.0),
        ))
        .id();
    assert_eq!(heard(&mut app, 20, None), vec!["lantern.out"]);
    // Standing still it hangs quiet; walking, it swings.
    assert!(heard(&mut app, 30, None).is_empty());
    assert_eq!(heard(&mut app, 90, Some(lantern)), vec!["lantern.swing"]);
    // Daybreak: put away.
    app.world.despawn(lantern);
    assert_eq!(heard(&mut app, 5, None), vec!["lantern.away"]);
    // Someone else's far off is not heard, nor with the sound off.
    app.world.spawn((
        Name::new("Carried lantern"),
        Transform::from_xyz(80.0, 0.75, 0.0),
    ));
    assert!(heard(&mut app, 10, None).is_empty());
    app.world.resource_mut::<AudioSettings>().carried_lantern = false;
    app.world.spawn((
        Name::new("Carried lantern"),
        Transform::from_xyz(0.3, 0.75, 0.0),
    ));
    assert!(heard(&mut app, 10, None).is_empty());
}

#[test]
fn shots_are_heard_loosed_going_by_and_landing_and_the_hands_drawing_and_reloading() {
    use engine_world::animation::AnimationTrigger;
    use engine_world::{DamageEvent, DamageKind, ItemClass, Loadout, ProjectileTrace};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let heard = |app: &mut App, frames: usize| -> Vec<String> {
        let mut h = Vec::new();
        for _ in 0..frames {
            app.update();
            h.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("shot."))
                    .map(|c| c.name.clone()),
            );
        }
        h.sort();
        h
    };
    let armed = |app: &mut App, x: f64, z: f64, main: ItemClass| {
        app.world
            .spawn((
                Loadout {
                    main,
                    ..Default::default()
                },
                Transform::from_xyz(x, 0.0, z),
            ))
            .id()
    };
    let archer = armed(&mut app, -15.0, 5.0, ItemClass::Bow);
    let rifle = armed(&mut app, 20.0, 5.0, ItemClass::Firearm);
    let mage = armed(&mut app, 0.0, 10.0, ItemClass::SpellFocus);
    let far = armed(&mut app, 0.0, 400.0, ItemClass::Firearm);
    app.update();
    let shoot = |app: &mut App, who: Entity, from: DVec3, to: DVec3, speed: f32| {
        app.world.write_message(ProjectileTrace {
            from,
            to,
            radius: 0.05,
            speed,
            shooter: Some(who),
        });
    };
    // An archer draws and looses past your face into the earth behind you.
    app.world.write_message(AnimationTrigger {
        entity: archer,
        name: "draw".into(),
    });
    assert_eq!(heard(&mut app, 2), vec!["shot.draw"]);
    shoot(
        &mut app,
        archer,
        DVec3::new(-15.0, 1.5, 5.0),
        DVec3::new(10.0, 0.0, -3.0),
        60.0,
    );
    assert_eq!(
        heard(&mut app, 20),
        vec!["shot.by", "shot.lands", "shot.loose"]
    );
    // A rifle shot that finds a body: the report, but no landing (that is the blow's sound).
    let body = DVec3::new(3.0, 1.0, 9.0);
    shoot(&mut app, rifle, DVec3::new(20.0, 1.5, 5.0), body, 600.0);
    app.world.write_message(DamageEvent {
        target: archer,
        amount: 10.0,
        kind: DamageKind::Ballistic,
        point: body,
        impulse: Vec3::ZERO,
        source: Some(rifle),
    });
    assert_eq!(heard(&mut app, 20), vec!["shot.report"]);
    app.world.write_message(AnimationTrigger {
        entity: rifle,
        name: "reload".into(),
    });
    assert_eq!(heard(&mut app, 2), vec!["shot.reload"]);
    // A fight far off is a distant report; a spell bolt is not a shot.
    shoot(
        &mut app,
        far,
        DVec3::new(0.0, 1.5, 400.0),
        DVec3::new(0.0, 0.0, 450.0),
        600.0,
    );
    shoot(
        &mut app,
        mage,
        DVec3::new(0.0, 1.5, 10.0),
        DVec3::new(0.0, 1.5, -10.0),
        40.0,
    );
    assert_eq!(heard(&mut app, 20), vec!["shot.report_far"]);
    // Not with the shot sounds off.
    app.world.resource_mut::<AudioSettings>().shots = false;
    shoot(
        &mut app,
        rifle,
        DVec3::new(20.0, 1.5, 5.0),
        DVec3::new(0.0, 0.0, 3.0),
        600.0,
    );
    assert!(heard(&mut app, 20).is_empty());
}

#[test]
fn the_town_dog_whines_snuffles_and_snaps_up_its_scrap_near_you_only() {
    use engine_world::animation::{AnimationTrigger, BodyRequest};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let dog = app.world.spawn(Transform::from_xyz(1.0, 0.0, -3.0)).id();
    let fishmonger = app.world.spawn(Transform::from_xyz(2.0, 0.0, -2.0)).id();
    let far = app.world.spawn(Transform::from_xyz(90.0, 0.0, 0.0)).id();
    let wolf = app
        .world
        .spawn((
            BodyRequest {
                kind: "wolf".into(),
                ..Default::default()
            },
            Transform::from_xyz(-2.0, 0.0, -2.0),
        ))
        .id();
    app.update();
    for (who, name) in [
        (dog, "beg"),
        (dog, "sniff"),
        (fishmonger, "toss_scrap"),
        (dog, "catch"),
        (far, "beg"),
        (wolf, "sniff"),
        (dog, "howl"),
    ] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    app.update();
    let mut heard: Vec<String> = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .map(|c| c.name.clone())
        .filter(|n| n.starts_with("dog."))
        .collect();
    heard.sort();
    assert_eq!(heard, ["dog.catch", "dog.sniff", "dog.toss", "dog.whine"]);
}

#[test]
fn a_cave_drips_and_a_barrow_is_still_but_the_hillside_is_neither() {
    use engine_world::{Room, RoomBox};
    let mut app = app();
    app.world.spawn((
        Room {
            name: "hill.cave.chamber".into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(8.0, 3.0, 10.0),
            }],
            indoor: true,
            reverb_s: 3.0,
            ..Default::default()
        },
        Transform::from_xyz(0.0, 2.0, 0.0),
    ));
    app.world.spawn((
        Room {
            name: "ruthven.barrow.hall".into(),
            boxes: vec![RoomBox {
                center: Vec3::ZERO,
                half_extents: Vec3::new(3.0, 1.5, 8.0),
            }],
            indoor: true,
            reverb_s: 2.2,
            ..Default::default()
        },
        Transform::from_xyz(100.0, 1.5, 0.0),
    ));
    let you = app
        .world
        .spawn((
            AudioListener::default(),
            Transform::from_xyz(0.0, 1.7, 40.0),
        ))
        .id();
    let heard = |app: &mut App, at: DVec3, secs: usize| {
        app.world.get_mut::<Transform>(you).unwrap().translation = at;
        let mut names = Vec::new();
        for _ in 0..secs * 30 {
            app.update();
            names.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .map(|c| c.name.clone())
                    .filter(|n| n.starts_with("underground")),
            );
        }
        names
    };
    assert!(heard(&mut app, DVec3::new(0.0, 1.7, 40.0), 5).is_empty());
    let cave = heard(&mut app, DVec3::new(0.0, 1.7, 0.0), 12);
    assert!(cave.iter().any(|n| n == "underground.cave"), "{cave:?}");
    assert!(
        cave.iter().filter(|n| *n == "underground.drip").count() >= 3,
        "{cave:?}"
    );
    let barrow = heard(&mut app, DVec3::new(100.0, 1.7, 0.0), 30);
    assert!(
        barrow.iter().any(|n| n == "underground.barrow"),
        "{barrow:?}"
    );
    assert!(barrow.iter().any(|n| n == "underground.grit"), "{barrow:?}");
    assert!(
        barrow.iter().filter(|n| *n == "underground.drip").count() <= 4,
        "{barrow:?}"
    );
}

#[test]
fn the_pie_man_rings_and_a_sale_is_served_and_paid_near_you() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let pieman = app.world.spawn(Transform::from_xyz(-2.0, 0.0, -3.0)).id();
    let buyer = app.world.spawn(Transform::from_xyz(-1.0, 0.0, -2.0)).id();
    let far = app.world.spawn(Transform::from_xyz(300.0, 0.0, 0.0)).id();
    app.update();
    for (kind, actor, target, item) in [
        ("hawk", pieman, None, "pies"),
        ("buy", buyer, Some(pieman), "pies"),
        ("hawk", far, None, "pies"),
        ("buy", buyer, Some(pieman), "cloth"),
    ] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target,
            item: item.into(),
            amount: 1.0,
            ..Default::default()
        });
    }
    app.update();
    let mut heard: Vec<String> = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .map(|c| c.name.clone())
        .filter(|n| n.starts_with("hawker"))
        .collect();
    heard.sort();
    assert_eq!(heard, ["hawker.bell", "hawker.paid", "hawker.serve.pies"]);
}

#[test]
fn a_sprint_leaves_you_breathing_hard_until_you_get_your_wind_back() {
    use engine_world::{LocomotionMode, LocomotionState};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 3.0)));
    let runner = app
        .world
        .spawn((
            LocomotionState {
                mode: LocomotionMode::Sprint,
                ..Default::default()
            },
            Transform::from_xyz(0.0, 0.0, 0.0),
        ))
        .id();
    // Someone sprinting across the square is not you.
    app.world.spawn((
        LocomotionState {
            mode: LocomotionMode::Sprint,
            ..Default::default()
        },
        Transform::from_xyz(40.0, 0.0, 0.0),
    ));
    let heard = |app: &mut App, secs: f32| -> Vec<String> {
        let mut all = Vec::new();
        for _ in 0..(secs * 30.0) as usize {
            app.update();
            all.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("winded."))
                    .map(|c| c.name.clone()),
            );
        }
        all
    };
    // The first seconds of a sprint are easy.
    assert!(heard(&mut app, 3.0).is_empty());
    let running = heard(&mut app, 9.0);
    assert!(running.len() >= 3, "{running:?}");
    assert!(running.iter().all(|c| c == "winded.breath"));
    app.world.get_mut::<LocomotionState>(runner).unwrap().mode = LocomotionMode::Idle;
    let resting = heard(&mut app, 25.0);
    let breaths = resting.iter().filter(|c| *c == "winded.breath").count();
    assert!(breaths >= 3, "still blowing a while: {resting:?}");
    assert_eq!(resting.last().map(String::as_str), Some("winded.recover"));
    assert!(heard(&mut app, 10.0).is_empty(), "and then quiet");
}

/// A gabled roof over x < 0 (ridge 9 m along x, eaves 6 m at z = ±4) and a street at y = 0.
struct Gable(engine_world::SurfaceId);

impl Gable {
    fn roof_y(x: f64, z: f64) -> Option<f64> {
        (x < 0.0 && z.abs() <= 4.0).then(|| 9.0 - 0.75 * z.abs())
    }
}

impl engine_world::physics::PhysicsQuery for Gable {
    fn raycast(
        &self,
        origin: DVec3,
        dir: Vec3,
        max_distance: f32,
        filter: &engine_world::physics::QueryFilter,
    ) -> Option<engine_world::physics::Hit> {
        if dir.y > -0.9 {
            return None;
        }
        let roof = Entity::from_raw_u32(7).unwrap();
        let street = Entity::from_raw_u32(8).unwrap();
        let (entity, y, normal) = match Self::roof_y(origin.x, origin.z) {
            Some(y) if origin.y >= y && !filter.exclude.contains(&roof) => (
                roof,
                y,
                Vec3::new(0.0, 1.0, 0.75 * origin.z.signum() as f32).normalize(),
            ),
            _ if origin.y >= 0.0 && !filter.exclude.contains(&street) => (street, 0.0, Vec3::Y),
            _ => return None,
        };
        let distance = (origin.y - y) as f32;
        (distance <= max_distance).then(|| engine_world::physics::Hit {
            entity,
            point: DVec3::new(origin.x, y, origin.z),
            normal,
            distance,
            surface: self.0,
        })
    }
    fn shapecast(
        &self,
        _: &engine_world::physics::ColliderShape,
        _: DVec3,
        _: Quat,
        _: Vec3,
        _: f32,
        _: &engine_world::physics::QueryFilter,
    ) -> Option<engine_world::physics::Hit> {
        None
    }
    fn overlap(
        &self,
        _: &engine_world::physics::ColliderShape,
        _: DVec3,
        _: Quat,
        _: &engine_world::physics::QueryFilter,
        _: &mut Vec<Entity>,
    ) {
    }
    fn closest_point(
        &self,
        _: DVec3,
        _: f32,
        _: &engine_world::physics::QueryFilter,
    ) -> Option<engine_world::physics::Hit> {
        None
    }
}

#[test]
fn tiles_clack_on_a_roof_and_a_hard_landing_sends_one_down_to_the_street() {
    let mut app = app();
    let rock = app
        .world
        .resource::<SurfaceMaterials>()
        .id_or_default("rock");
    app.insert_resource(engine_world::physics::PhysicsQueries(std::sync::Arc::new(
        Gable(rock),
    )));
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(-2.0, 10.0, 0.0),
    ));
    let runner = app.world.spawn(Transform::from_xyz(-1.0, 8.25, 1.0)).id();
    let land = |app: &mut App, at: DVec3, load: f32| {
        app.world.write_message(GroundContact {
            position: at,
            normal: Vec3::Y,
            size: [0.11, 0.28],
            yaw: 0.0,
            load_kg: load,
            speed: 1.0,
            kind: ContactKind::Foot,
            surface: Some(rock),
            entity: Some(runner),
        });
    };
    let heard = |app: &mut App, frames: usize| -> Vec<String> {
        let mut all = Vec::new();
        for _ in 0..frames {
            app.update();
            all.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("roofs."))
                    .map(|c| c.name.clone()),
            );
        }
        all
    };
    app.update();
    land(&mut app, DVec3::new(-1.0, 8.25, 1.0), 75.0);
    assert!(heard(&mut app, 2).contains(&"roofs.tile".to_string()));
    // The same stone underfoot in the street is no roof.
    land(&mut app, DVec3::new(3.0, 0.0, 1.0), 75.0);
    assert!(heard(&mut app, 2).is_empty());
    let mut all = Vec::new();
    for _ in 0..8 {
        land(&mut app, DVec3::new(-1.0, 8.25, 1.0), 165.0);
        all.extend(heard(&mut app, 125));
    }
    assert!(all.iter().any(|c| c == "roofs.loose"), "{all:?}");
    assert!(all.iter().any(|c| c == "roofs.smash"), "{all:?}");
}

#[test]
fn a_dart_trap_is_heard_found_disarmed_and_sprung_near_you_only() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let you = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    let plate = app.world.spawn(Transform::from_xyz(0.0, 0.0, -2.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -200.0)).id();
    app.update();
    for (kind, target, amount) in [
        ("trap_found", Some(plate), 1.0),
        ("trap_disarmed", Some(plate), 1.0),
        ("trap_sprung", None, 8.0),
        ("trap_sprung", Some(far), 0.0),
        ("dungeon_cleared", Some(plate), 1.0),
    ] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(you),
            target,
            item: "darts".into(),
            amount,
            ..Default::default()
        });
    }
    app.update();
    let mut heard: Vec<String> = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .map(|c| c.name.clone())
        .filter(|n| n.starts_with("trap"))
        .collect();
    heard.sort();
    assert_eq!(heard, ["trap.disarmed", "trap.found", "trap.sprung.hit"]);
}

#[test]
fn a_gate_winds_up_on_its_lever_a_seam_is_struck_and_far_stones_are_not_heard() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let you = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    let gate = app.world.spawn(Transform::from_xyz(0.0, 0.0, -4.0)).id();
    let seam = app.world.spawn(Transform::from_xyz(1.5, 1.0, 0.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -200.0)).id();
    app.update();
    for (kind, target, amount) in [
        ("gate_opened", Some(gate), 1.0),
        ("ore_struck", Some(seam), 1.0),
        ("hidden_way", Some(far), 1.0),
        ("bounty_paid", None, 40.0),
        ("bounty_done", None, 1.0),
    ] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(you),
            target,
            amount,
            ..Default::default()
        });
    }
    app.update();
    let mut heard: Vec<String> = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .map(|c| c.name.clone())
        .filter(|n| {
            ["gate", "ore", "hidden", "bounty"]
                .iter()
                .any(|p| n.starts_with(p))
        })
        .collect();
    heard.sort();
    assert_eq!(
        heard,
        ["bounty.paid", "gate.lever", "gate.opening", "ore.struck"]
    );
}

#[test]
fn a_town_gate_is_heard_barred_and_unbarred_not_as_cave_bars() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let aside = Transform::from_xyz(3.0, 0.08, -6.0);
    let bar = app
        .world
        .spawn((Name::new("halfbell gate bar"), aside))
        .id();
    let guard = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(1.0, 0.0, -4.0),
        ))
        .id();
    let hero = app.world.spawn(Transform::from_xyz(0.0, 0.0, -5.0)).id();
    app.update();
    let heard = |app: &App| {
        let mut h: Vec<String> = app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .map(|c| c.name.clone())
            .filter(|n| n.starts_with("gate"))
            .collect();
        h.sort();
        h
    };
    // Nine: the bar goes across.
    *app.world.get_mut::<Transform>(bar).unwrap() = Transform::from_xyz(0.0, 1.25, -5.0);
    app.update();
    assert_eq!(heard(&app), ["gate.barred"]);
    // The watch lets the hero through, and a hue shuts it: no cave lever or bars.
    for (kind, target) in [("gate_opened", Some(guard)), ("gate_shut", None)] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(hero),
            target,
            item: "word".into(),
            ..Default::default()
        });
    }
    app.update();
    assert!(heard(&app).is_empty(), "{:?}", heard(&app));
    // Dawn: off and laid along the wall.
    *app.world.get_mut::<Transform>(bar).unwrap() = aside;
    app.update();
    assert_eq!(heard(&app), ["gate.bar_laid", "gate.unbarred"]);
    // Moved along the ground, it is not heard.
    app.world.get_mut::<Transform>(bar).unwrap().translation.x += 1.0;
    app.update();
    assert!(heard(&app).is_empty());
}

#[test]
fn a_horse_fed_an_apple_is_heard_eating_it_from_the_hand() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(0.0, 0.0, -2.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -60.0)).id();
    app.update();
    for (kind, horse) in [
        ("horse_fed", near),
        ("horse_fed", far),
        ("horse_uneasy", near),
    ] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            target: Some(horse),
            item: "apple".into(),
            ..Default::default()
        });
    }
    app.update();
    let heard: Vec<String> = app
        .world
        .resource::<Messages<AudioCue>>()
        .iter_current_update_messages()
        .map(|c| c.name.clone())
        .filter(|n| n.starts_with("grazing"))
        .collect();
    assert_eq!(heard, ["grazing.from_hand"]);
}

#[test]
fn villagers_heard_talking_by_turns_nearby_and_a_stool_set_down() {
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app
        .world
        .spawn((
            Name::new("Agnes"),
            AnimationParams::default(),
            Transform::from_xyz(2.0, 0.0, -2.0),
        ))
        .id();
    let far = app
        .world
        .spawn((
            Name::new("Walter"),
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -80.0),
        ))
        .id();
    let mut carrying = AnimationParams::default();
    carrying.set("carry_stool", 1.0);
    let maud = app
        .world
        .spawn((carrying, Transform::from_xyz(-2.0, 0.0, -2.0)))
        .id();
    app.update();
    for e in [near, far] {
        app.world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set("talk_gesture", 1.0);
    }
    app.world
        .get_mut::<AnimationParams>(maud)
        .unwrap()
        .set("carry_stool", 0.0);
    let mut heard = Vec::new();
    for _ in 0..5 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("talk") || c.name.starts_with("stool"))
                .map(|c| (c.name.clone(), c.position.unwrap().z < -50.0)),
        );
    }
    heard.sort();
    assert_eq!(
        heard,
        [
            ("stool.down".to_string(), false),
            ("talk".to_string(), false)
        ]
    );
}

#[test]
fn the_step_is_swept_the_cloth_shaken_and_the_logs_split_near_you() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut sweeping = AnimationParams::default();
    sweeping.set("sweep", 1.0);
    app.world
        .spawn((sweeping, Transform::from_xyz(2.0, 0.0, -1.0)));
    let mut axe = AnimationParams::default();
    axe.set("axe", 1.0);
    let chopper = app
        .world
        .spawn((axe, Transform::from_xyz(8.0, 0.0, -10.0)))
        .id();
    let cook = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-3.0, 0.0, -2.0),
        ))
        .id();
    app.update();
    for (who, name) in [(chopper, "chop"), (cook, "chop"), (cook, "shake_cloth")] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    let mut heard = Vec::new();
    for _ in 0..60 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("chores."))
                .map(|c| c.name.clone()),
        );
    }
    let count = |n: &str| heard.iter().filter(|c| *c == n).count();
    // A chop without the axe in hand (a cook's) is not the woodpile's.
    assert_eq!(count("chores.chop"), 1, "{heard:?}");
    assert_eq!(count("chores.shake"), 1);
    // Two seconds of sweeping is a few strokes.
    assert!((2..=4).contains(&count("chores.sweep")), "{heard:?}");
}

#[test]
fn a_rabbit_thumps_near_you_and_a_boar_wallows_until_it_gets_up() {
    use engine_world::AnimalCall;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let rabbit = app.world.spawn(Transform::from_xyz(3.0, 0.0, -4.0)).id();
    let far = app.world.spawn(Transform::from_xyz(60.0, 0.0, 0.0)).id();
    let boar = app.world.spawn(Transform::from_xyz(-6.0, 0.0, -8.0)).id();
    app.update();
    for (who, species, call) in [
        (rabbit, "rabbit", "thump"),
        (far, "rabbit", "thump"),
        (boar, "boar", "wallow"),
    ] {
        let p = app.world.get::<Transform>(who).unwrap().translation;
        app.world.write_message(AnimalCall {
            entity: who,
            position: p + DVec3::Y * 0.3,
            species: species.into(),
            call: call.into(),
            urgency: 0.5,
        });
    }
    let mut heard = Vec::new();
    let listen = |app: &mut App, frames: usize, heard: &mut Vec<String>| {
        for _ in 0..frames {
            app.update();
            heard.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("doings.") || c.name.starts_with("animal."))
                    .map(|c| c.name.clone()),
            );
        }
    };
    listen(&mut app, 120, &mut heard);
    let count = |h: &[String], n: &str| h.iter().filter(|c| *c == n).count();
    // The near rabbit only, and as a thump, not barked as a voice.
    assert_eq!(count(&heard, "doings.thump"), 1, "{heard:?}");
    assert!(!heard.iter().any(|c| c.starts_with("animal.")), "{heard:?}");
    // Four seconds in the mud is a few squelches.
    assert!(
        (2..=5).contains(&count(&heard, "doings.wallow")),
        "{heard:?}"
    );
    // Up and off: the wallow is over.
    app.world.get_mut::<Transform>(boar).unwrap().translation = DVec3::new(-2.0, 0.0, -14.0);
    let mut after = Vec::new();
    listen(&mut app, 120, &mut after);
    assert_eq!(count(&after, "doings.wallow"), 0, "{after:?}");
}

#[test]
fn a_summoned_golem_climbs_out_walks_heavily_and_crumbles_when_it_falls() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let golem = app
        .world
        .spawn((
            Name::new("Summoned golem"),
            Transform::from_xyz(3.0, -2.9, -6.0),
        ))
        .id();
    // Not a creature: magic's pieces are named too.
    app.world.spawn((
        Name::new("Minion piece"),
        Transform::from_xyz(2.0, 0.0, -5.0),
    ));
    let mut heard = Vec::new();
    let listen = |app: &mut App, heard: &mut Vec<String>| {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("minion."))
                .map(|c| c.name.clone()),
        );
    };
    // Up out of the floor (1.8 s at 30 fps), then a few meters' walk.
    for f in 0..60 {
        let y = -2.9 * (1.0 - f as f64 / 54.0).max(0.0);
        app.world.get_mut::<Transform>(golem).unwrap().translation = DVec3::new(3.0, y, -6.0);
        listen(&mut app, &mut heard);
    }
    for f in 0..90 {
        app.world.get_mut::<Transform>(golem).unwrap().translation =
            DVec3::new(3.0 - f as f64 * 0.043, 0.0, -6.0);
        listen(&mut app, &mut heard);
    }
    app.world.despawn(golem);
    for _ in 0..5 {
        listen(&mut app, &mut heard);
    }
    let count = |n: &str| heard.iter().filter(|c| *c == n).count();
    assert_eq!(count("minion.golem.rise"), 1, "{heard:?}");
    // About 3.9 m at 0.75 m a footfall.
    assert!((4..=6).contains(&count("minion.golem.step")), "{heard:?}");
    assert_eq!(count("minion.golem.death"), 1, "{heard:?}");
}

#[test]
fn a_horse_heard_grazing_close_but_not_far_nor_heads_up_nor_a_wolf_sniffing() {
    use engine_world::animation::{AnimationParams, BodyRequest};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut down = AnimationParams::default();
    down.set("graze", 1.0);
    app.world.spawn((
        BodyRequest::new("horse"),
        down.clone(),
        Transform::from_xyz(3.0, 0.0, -3.0),
    ));
    app.world.spawn((
        BodyRequest::new("horse"),
        down.clone(),
        Transform::from_xyz(0.0, 0.0, -90.0),
    ));
    app.world.spawn((
        BodyRequest::new("sheep"),
        AnimationParams::default(),
        Transform::from_xyz(-2.0, 0.0, -2.0),
    ));
    app.world.spawn((
        BodyRequest::new("wolf"),
        down,
        Transform::from_xyz(-3.0, 0.0, 2.0),
    ));
    let mut heard = Vec::new();
    for _ in 0..60 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("grazing"))
                .map(|c| (c.name.clone(), c.position.unwrap().x > 1.0)),
        );
    }
    heard.dedup();
    assert_eq!(heard, [("grazing.graze".to_string(), true)]);
}

#[test]
fn rain_shaken_off_in_a_doorway_and_a_stumble_heard_close_only() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(2.0, 0.0, -1.0),
        ))
        .id();
    let far = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -60.0),
        ))
        .id();
    app.update();
    for (who, name) in [(near, "shake_off"), (near, "stumble"), (far, "stumble")] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    let mut heard = Vec::new();
    for _ in 0..3 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("chores"))
                .map(|c| c.name.clone()),
        );
    }
    heard.sort();
    assert_eq!(heard, ["chores.shake_off", "chores.stumble"]);
}

#[test]
fn a_cast_and_a_landed_fish_heard_near_and_a_far_bite_not() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 2.0)));
    let angler = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -1.0),
        ))
        .id();
    let far = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -200.0),
        ))
        .id();
    app.update();
    app.world.write_message(AnimationTrigger {
        entity: angler,
        name: "cast".into(),
    });
    app.world.write_message(AnimationTrigger {
        entity: far,
        name: "bite".into(),
    });
    app.world.write_message(StoryEvent {
        kind: "fish_caught".into(),
        actor: Some(angler),
        target: None,
        item: "perch".into(),
        place: String::new(),
        amount: 0.4,
    });
    let mut heard = Vec::new();
    for _ in 0..3 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("angling"))
                .map(|c| c.name.clone()),
        );
    }
    heard.sort();
    assert_eq!(heard, ["angling.cast", "angling.landed"]);
}

#[test]
fn a_drain_pouring_near_is_heard_once_held_and_a_far_one_not() {
    use engine_world::WaterPour;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(3.0, 0.0, -3.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -400.0)).id();
    app.update();
    let mut heard = Vec::new();
    for frame in 0..30 {
        if frame % 10 == 0 {
            for (who, z) in [(near, -3.0), (far, -400.0)] {
                app.world.write_message(WaterPour {
                    position: DVec3::new(3.0, 0.0, z),
                    flow_l_s: 3.0,
                    drop_m: 2.0,
                    source: Some(who),
                });
            }
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("pour"))
                .map(|c| (c.name.clone(), c.position.unwrap().z > -10.0)),
        );
    }
    assert_eq!(heard, [("pour.stone".to_string(), true)]);
}

#[test]
fn dice_thrown_at_a_near_tray_and_the_game_won_are_heard_and_a_far_tray_not() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 1.25, 0.0),
    ));
    let tray = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.8, -0.6),
        ))
        .id();
    let far = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.8, -40.0),
        ))
        .id();
    let you = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    app.update();
    for (who, name) in [
        (tray, "dice_throw"),
        (far, "dice_shake"),
        (tray, "throw"),
        (tray, "dice_pay"),
    ] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    app.world.write_message(StoryEvent {
        kind: "dice_won".into(),
        actor: Some(you),
        target: None,
        item: String::new(),
        place: String::new(),
        amount: 20.0,
    });
    let mut heard = Vec::new();
    for _ in 0..3 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("dice"))
                .map(|c| (c.name.clone(), c.position.map(|p| p.z.round() as i32))),
        );
    }
    heard.sort();
    // The win is placed at the tray just played, not at the player.
    assert_eq!(
        heard,
        [
            ("dice.throw".to_string(), Some(-1)),
            ("dice.won".to_string(), Some(-1))
        ]
    );
}

#[test]
fn a_flock_going_up_near_is_heard_once_and_a_far_heron_not() {
    use engine_world::animation::{AnimationParams, BodyRequest};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let sitting = || {
        let mut p = AnimationParams::default();
        p.set("fly", 0.0);
        p
    };
    let flock: Vec<Entity> = (0..6)
        .map(|k| {
            app.world
                .spawn((
                    sitting(),
                    Transform::from_xyz(5.0 + k as f64 * 0.3, 0.0, -3.0),
                ))
                .id()
        })
        .collect();
    let heron = app
        .world
        .spawn((
            sitting(),
            BodyRequest::new("heron"),
            Transform::from_xyz(0.0, 0.0, -300.0),
        ))
        .id();
    // A dog has no `fly`: not a bird.
    app.world.spawn((
        AnimationParams::default(),
        Transform::from_xyz(2.0, 0.0, 0.0),
    ));
    app.update();
    let mut heard = Vec::new();
    for frame in 0..30 {
        if frame == 2 {
            for &e in flock.iter().chain([&heron]) {
                app.world
                    .get_mut::<AnimationParams>(e)
                    .unwrap()
                    .set("fly", 1.0);
            }
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("wings"))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(heard, ["wings.up.small"]);
}

#[test]
fn a_mount_near_and_a_whistle_far_are_heard_and_a_far_dismount_not() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(2.0, 0.0, -3.0)).id();
    let whistler = app.world.spawn(Transform::from_xyz(0.0, 0.0, -100.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -300.0)).id();
    app.update();
    for (who, name) in [(near, "mount"), (whistler, "whistle"), (far, "dismount")] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    let mut heard = Vec::new();
    for _ in 0..3 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("riding"))
                .map(|c| c.name.clone()),
        );
    }
    heard.sort();
    assert_eq!(heard, ["riding.mount", "riding.whistle"]);
}

#[test]
fn a_fox_pouncing_near_and_a_deer_rearing_are_heard_and_far_ones_not() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let fox = app.world.spawn(Transform::from_xyz(4.0, 0.0, -4.0)).id();
    let deer = app.world.spawn(Transform::from_xyz(-8.0, 0.0, -6.0)).id();
    let far_fox = app.world.spawn(Transform::from_xyz(0.0, 0.0, -200.0)).id();
    app.update();
    for (who, name) in [(fox, "pounce"), (deer, "rear"), (far_fox, "pounce")] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    let mut heard = Vec::new();
    for _ in 0..3 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("wild"))
                .map(|c| c.name.clone()),
        );
    }
    heard.sort();
    assert_eq!(heard, ["wild.pounce", "wild.rear"]);
}

#[test]
fn a_shop_opening_near_is_heard_its_take_in_is_the_shops_and_a_far_one_not() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let keeper = app.world.spawn(Transform::from_xyz(-5.0, 0.0, -4.0)).id();
    let buyer = app.world.spawn(Transform::from_xyz(-4.5, 0.0, -3.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -300.0)).id();
    app.update();
    let mut heard = Vec::new();
    let mut step = |app: &mut App, triggers: &[(Entity, &str)], stories: &[StoryEvent]| {
        for s in stories {
            app.world.write_message(s.clone());
        }
        for (who, name) in triggers {
            app.world.write_message(AnimationTrigger {
                entity: *who,
                name: (*name).into(),
            });
        }
        for _ in 0..3 {
            app.update();
            heard.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("shop") || c.name.starts_with("laundry"))
                    .map(|c| c.name.clone()),
            );
        }
    };
    let opened = StoryEvent {
        kind: "shop_open".into(),
        actor: Some(keeper),
        item: "pots".into(),
        ..Default::default()
    };
    step(
        &mut app,
        &[(keeper, "open_shutter"), (far, "open_shutter")],
        &[],
    );
    step(&mut app, &[(keeper, "lay_out")], &[opened]);
    let bought = StoryEvent {
        kind: "buy".into(),
        actor: Some(buyer),
        target: Some(keeper),
        item: "pots".into(),
        ..Default::default()
    };
    step(&mut app, &[(keeper, "serve_board")], &[bought]);
    step(&mut app, &[(keeper, "lay_out")], &[]);
    step(&mut app, &[(keeper, "take_in")], &[]);
    for _ in 0..40 {
        app.update();
    }
    heard.extend(
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("shop"))
            .map(|c| c.name.clone()),
    );
    assert_eq!(
        heard,
        [
            "shop.open",
            "shop.lay.pots",
            "shop.paid",
            "shop.serve.pots",
            "shop.lay.pots",
            "shop.take.pots"
        ]
    );
}

#[test]
fn a_cooper_out_of_doors_is_heard_at_its_hoops_not_an_anvil_and_its_take_in_is_its_work() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let cooper = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(3.0, 0.0, -4.0),
        ))
        .id();
    let far = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -400.0),
        ))
        .id();
    app.update();
    for who in [cooper, far] {
        app.world.write_message(StoryEvent {
            kind: "craft_out".into(),
            actor: Some(who),
            item: "cooper".into(),
            ..Default::default()
        });
    }
    app.update();
    for who in [cooper, far] {
        app.world
            .get_mut::<AnimationParams>(who)
            .unwrap()
            .set("hammer", 1.0);
    }
    let mut heard = Vec::new();
    let listen = |app: &mut App, heard: &mut Vec<String>, frames: usize| {
        for _ in 0..frames {
            app.update();
            heard.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| {
                        c.name.starts_with("trade")
                            || c.name.starts_with("work")
                            || c.name.starts_with("laundry")
                            || c.name.starts_with("shop")
                    })
                    .map(|c| c.name.clone()),
            );
        }
    };
    listen(&mut app, &mut heard, 90);
    for who in [cooper, far] {
        app.world
            .get_mut::<AnimationParams>(who)
            .unwrap()
            .set("hammer", 0.0);
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: "take_in".into(),
        });
    }
    listen(&mut app, &mut heard, 3);
    assert_eq!(heard, ["trade.work.cooper", "trade.carry.cooper"]);
}

#[test]
fn a_neighbour_limewashing_near_is_heard_at_the_bucket_and_the_wall_and_a_far_one_not() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(2.0, 0.0, -4.0),
        ))
        .id();
    let far = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -300.0),
        ))
        .id();
    app.update();
    let mut heard = Vec::new();
    let listen = |app: &mut App, heard: &mut Vec<String>, frames: usize| {
        for _ in 0..frames {
            app.update();
            heard.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("limewash"))
                    .map(|c| c.name.clone()),
            );
        }
    };
    for who in [near, far] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: "set_down_bucket".into(),
        });
    }
    listen(&mut app, &mut heard, 2);
    for who in [near, far] {
        app.world
            .get_mut::<AnimationParams>(who)
            .unwrap()
            .set("limewash", 1.0);
    }
    listen(&mut app, &mut heard, 30);
    for who in [near, far] {
        app.world
            .get_mut::<AnimationParams>(who)
            .unwrap()
            .set("limewash", 0.0);
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: "dip_brush".into(),
        });
    }
    listen(&mut app, &mut heard, 2);
    assert_eq!(
        heard,
        ["limewash.set_down", "limewash.brush", "limewash.dip"]
    );
    // The bucket on the other hand along the wall.
    app.world.write_message(AnimationTrigger {
        entity: near,
        name: "dip_brush_left".into(),
    });
    heard.clear();
    listen(&mut app, &mut heard, 2);
    assert_eq!(heard, ["limewash.dip"]);
}

#[test]
fn a_market_sale_near_is_heard_as_its_ware_handed_over_and_a_far_one_not() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(2.0, 0.0, -3.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -300.0)).id();
    let buyer = app.world.spawn(Transform::from_xyz(1.0, 0.0, -2.0)).id();
    app.update();
    // A hand_over with no sale known is not a market's.
    app.world.write_message(AnimationTrigger {
        entity: near,
        name: "hand_over".into(),
    });
    let mut heard = Vec::new();
    app.update();
    heard.extend(
        app.world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("market.hand"))
            .map(|c| c.name.clone()),
    );
    for holder in [near, far] {
        app.world.write_message(StoryEvent {
            kind: "bought".into(),
            actor: Some(buyer),
            target: Some(holder),
            item: "eggs".into(),
            place: "market".into(),
            amount: 2.0,
        });
    }
    for k in 0..3 {
        if k == 1 {
            for holder in [near, far] {
                app.world.write_message(AnimationTrigger {
                    entity: holder,
                    name: "hand_over".into(),
                });
            }
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("market.hand"))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(heard, ["market.hand.eggs"]);
}

#[test]
fn time_slowing_is_heard_going_in_and_catching_up_and_a_hit_stop_is_not() {
    use engine_core::time::TimeDilation;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update();
    let mut heard = Vec::new();
    let listen = |app: &mut App, heard: &mut Vec<String>, frames: usize| {
        for _ in 0..frames {
            app.update();
            heard.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("slowtime") && c.name != "slowtime.heart")
                    .map(|c| c.name.clone()),
            );
        }
    };
    // A hit-stop: a single frame's dip.
    app.world
        .resource_mut::<TimeDilation>()
        .pulse("hit", 0.05, 0.0);
    listen(&mut app, &mut heard, 30);
    assert!(heard.is_empty(), "{heard:?}");
    app.world
        .resource_mut::<TimeDilation>()
        .hold("perception", 0.2, 0.05);
    listen(&mut app, &mut heard, 40);
    app.world
        .resource_mut::<TimeDilation>()
        .release("perception");
    listen(&mut app, &mut heard, 60);
    assert_eq!(heard, ["slowtime.in", "slowtime.out"]);
}

#[test]
fn the_rpgs_moments_past_the_limit_are_heard_and_a_far_surge_not() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(0.0, 0.0, -2.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -400.0)).id();
    app.update();
    let mut heard = Vec::new();
    let mut tell = |app: &mut App, kind: &str, who: Entity| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            ..Default::default()
        });
        for _ in 0..2 {
            app.update();
            heard.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("beyond"))
                    .map(|c| c.name.clone()),
            );
        }
    };
    tell(&mut app, "title", near);
    tell(&mut app, "awakened", near);
    tell(&mut app, "surge", far);
    tell(&mut app, "surge", near);
    tell(&mut app, "level_up", near);
    assert_eq!(heard, ["beyond.title", "beyond.awakened", "beyond.surge"]);
}

#[test]
fn a_village_taking_cover_bars_its_doors_and_opens_them_at_the_all_clear() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(4.0, 0.0, -3.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -300.0)).id();
    app.update();
    let mut heard = Vec::new();
    let mut listen = |app: &mut App, frames: usize| {
        for _ in 0..frames {
            app.update();
            heard.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("cover"))
                    .map(|c| c.name.clone()),
            );
        }
    };
    let tell = |app: &mut App, kind: &str| {
        for who in [near, far] {
            app.world.write_message(StoryEvent {
                kind: kind.into(),
                target: Some(who),
                item: "beast".into(),
                ..Default::default()
            });
        }
    };
    tell(&mut app, "sheltered");
    listen(&mut app, 120);
    // Told again while barred: once is enough.
    tell(&mut app, "sheltered");
    listen(&mut app, 120);
    tell(&mut app, "all_clear");
    listen(&mut app, 240);
    assert_eq!(heard, ["cover.barred", "cover.opened"]);
}

#[test]
fn sickness_and_the_blood_are_heard_and_a_far_change_not() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let hero = app.world.spawn(Transform::from_xyz(0.0, 0.0, -2.0)).id();
    let far = app
        .world
        .spawn(Transform::from_xyz(0.0, 0.0, -2_000.0))
        .id();
    app.update();
    let mut heard = Vec::new();
    let mut tell = |app: &mut App, kind: &str, item: &str, who: Entity| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            item: item.into(),
            amount: 2.0,
            ..Default::default()
        });
        for _ in 0..2 {
            app.update();
            heard.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("blood"))
                    .map(|c| c.name.clone()),
            );
        }
    };
    tell(&mut app, "caught", "rot_lung", hero);
    tell(&mut app, "fell_ill", "rot_lung", hero);
    tell(&mut app, "afflicted", "lycanthropy", hero);
    tell(&mut app, "change", "lycanthropy", far);
    tell(&mut app, "change", "lycanthropy", hero);
    tell(&mut app, "thirst", "vampirism", hero);
    assert_eq!(
        heard,
        [
            "blood.fell_ill",
            "blood.turned_beast",
            "blood.change",
            "blood.thirst"
        ]
    );
}

#[test]
fn a_villager_cries_out_once_at_a_fright_and_people_scream_at_the_beast() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let villager = app.world.spawn(Transform::from_xyz(3.0, 0.0, -4.0)).id();
    let wolf = app.world.spawn(Transform::from_xyz(0.0, 0.0, -15.0)).id();
    app.update();
    let mut kinds = Vec::new();
    let listen = |app: &mut App, kinds: &mut Vec<String>, frames: usize| {
        for _ in 0..frames {
            app.update();
            kinds.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("fright"))
                    .map(|c| c.name.clone()),
            );
        }
    };
    for _ in 0..2 {
        app.world.write_message(StoryEvent {
            kind: "danger".into(),
            actor: Some(wolf),
            target: Some(villager),
            item: "beast".into(),
            ..Default::default()
        });
        listen(&mut app, &mut kinds, 30);
    }
    assert_eq!(kinds.len(), 1, "{kinds:?}");
    app.world.write_message(StoryEvent {
        kind: "beast_seen".into(),
        actor: Some(wolf),
        item: "lycanthropy".into(),
        amount: 3.0,
        ..Default::default()
    });
    listen(&mut app, &mut kinds, 180);
    assert_eq!(kinds.len(), 4, "{kinds:?}");
    assert_eq!(kinds[1], "fright.scream");
}

#[test]
fn enchanting_is_heard_and_a_wands_bolt_bursts_where_it_lands_but_a_lone_burn_does_not() {
    use engine_world::{DamageEvent, DamageKind, StoryEvent};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let hero = app.world.spawn(Transform::from_xyz(1.0, 0.0, -3.0)).id();
    let foe = app.world.spawn(Transform::from_xyz(4.0, 0.0, -10.0)).id();
    app.update();
    let mut kinds = Vec::new();
    let listen = |app: &mut App, kinds: &mut Vec<String>, frames: usize| {
        for _ in 0..frames {
            app.update();
            kinds.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("enchant"))
                    .map(|c| c.name.clone()),
            );
        }
    };
    let hurt = |app: &mut App, kind: DamageKind, source: Entity| {
        app.world.write_message(DamageEvent {
            target: foe,
            amount: 10.0,
            kind,
            point: DVec3::new(4.0, 1.0, -10.0),
            impulse: Vec3::ZERO,
            source: Some(source),
        });
    };
    // A burn nobody loosed or struck with: not this module's.
    hurt(&mut app, DamageKind::Fire, hero);
    listen(&mut app, &mut kinds, 30);
    assert!(kinds.is_empty(), "{kinds:?}");
    for (word, place) in [("enchanted", "ember_edge"), ("curse_lifted", "priest")] {
        app.world.write_message(StoryEvent {
            kind: word.into(),
            actor: Some(hero),
            place: place.into(),
            ..Default::default()
        });
    }
    listen(&mut app, &mut kinds, 10);
    assert_eq!(
        kinds,
        ["enchant.bound", "enchant.curse_lifted"],
        "{kinds:?}"
    );
    kinds.clear();
    hurt(&mut app, DamageKind::Cold, hero);
    app.world.write_message(StoryEvent {
        kind: "wand_used".into(),
        actor: Some(hero),
        item: "wand".into(),
        place: "frostbite".into(),
        ..Default::default()
    });
    listen(&mut app, &mut kinds, 60);
    assert_eq!(kinds, ["enchant.wand", "enchant.bolt_hit"], "{kinds:?}");
    kinds.clear();
    // An enchanted blade's blow: the blow, then its fire a frame on.
    hurt(&mut app, DamageKind::Slash, hero);
    listen(&mut app, &mut kinds, 1);
    hurt(&mut app, DamageKind::Fire, hero);
    listen(&mut app, &mut kinds, 30);
    assert_eq!(kinds, ["enchant.flare"], "{kinds:?}");
}

#[test]
fn a_bouts_onlookers_and_the_lockup_are_heard_and_a_far_one_not() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let hero = app.world.spawn(Transform::from_xyz(2.0, 0.0, -6.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -400.0)).id();
    app.update();
    let mut kinds = Vec::new();
    for (word, item, who) in [
        ("bout_start", "bout.fists", hero),
        ("accused", "theft", far),
        ("punished", "assault", hero),
    ] {
        app.world.write_message(StoryEvent {
            kind: word.into(),
            actor: Some(who),
            item: item.into(),
            ..Default::default()
        });
    }
    for _ in 0..5 {
        app.update();
        kinds.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("justice"))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(
        kinds,
        ["justice.bout_start", "justice.punished"],
        "{kinds:?}"
    );
}

#[test]
fn the_household_weeps_over_its_dead_and_the_watch_kneeling_by_it_does_not() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let dead = app.world.spawn(Transform::from_xyz(0.0, 0.0, -5.0)).id();
    let kneel = |app: &mut App, x: f64| {
        let mut p = AnimationParams::default();
        p.set("mourn", 1.0);
        app.world.spawn((p, Transform::from_xyz(x, 0.0, -5.0))).id()
    };
    let wife = kneel(&mut app, -3.0);
    let _guard = kneel(&mut app, 3.0);
    app.update();
    app.world.write_message(StoryEvent {
        kind: "mourn".into(),
        actor: Some(dead),
        target: Some(wife),
        item: "murder".into(),
        ..Default::default()
    });
    let mut heard: Vec<(String, f64)> = Vec::new();
    for _ in 0..600 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("mourning"))
                .map(|c| (c.name.clone(), c.position.map_or(0.0, |p| p.x))),
        );
    }
    assert!(heard.len() >= 2, "{heard:?}");
    assert!(
        heard.iter().all(|(_, x)| *x < 0.0),
        "only the wife weeps: {heard:?}"
    );
}

#[test]
fn a_hunter_skinning_and_a_cold_villager_are_heard_but_the_players_own_cold_is_left_to_its_needs() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let body = |app: &mut App, x: f64, param: &str, v: f32| {
        let mut p = AnimationParams::default();
        p.set(param, v);
        app.world.spawn((p, Transform::from_xyz(x, 0.0, -3.0))).id()
    };
    let _hunter = body(&mut app, -3.0, "skin", 1.0);
    let _villager = body(&mut app, 0.5, "chill", 1.0);
    let player = body(&mut app, 3.0, "chill", 1.0);
    app.update();
    app.world.write_message(StoryEvent {
        kind: "need".into(),
        actor: Some(player),
        item: "chill".into(),
        amount: 5.0,
        ..Default::default()
    });
    let mut heard: Vec<(String, f64)> = Vec::new();
    for _ in 0..360 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("afield"))
                .map(|c| (c.name.clone(), c.position.map_or(0.0, |p| p.x))),
        );
    }
    let skins = heard.iter().filter(|(n, _)| n == "afield.skin").count();
    assert!(
        skins >= 2,
        "a round of skinning every few seconds: {heard:?}"
    );
    assert!(
        heard
            .iter()
            .any(|(n, x)| n == "afield.shiver" && (*x - 0.5).abs() < 0.1),
        "the villager shivers: {heard:?}"
    );
    assert!(
        heard.iter().all(|(_, x)| *x < 2.0),
        "the player's cold is its needs': {heard:?}"
    );
}

#[test]
fn a_coat_taken_off_the_fallen_is_cloth_and_buttons_not_a_knife_and_a_hide() {
    use engine_world::Appearance;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut p = AnimationParams::default();
    p.set("skin", 1.0);
    let hero = app
        .world
        .spawn((p, Transform::from_xyz(-1.0, 0.0, -2.0)))
        .id();
    // The fallen one lies before the knees, its feet (its root) a metre off.
    app.world
        .spawn((Appearance::default(), Transform::from_xyz(-1.0, 0.0, -3.1)));
    let mut heard: Vec<String> = Vec::new();
    for k in 0..300 {
        if k == 280 {
            app.world.write_message(AnimationTrigger {
                entity: hero,
                name: "take_hide".into(),
            });
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("afield"))
                .map(|c| c.name.clone()),
        );
    }
    assert!(heard.iter().any(|n| n == "afield.unbutton"), "{heard:?}");
    assert!(heard.iter().any(|n| n == "afield.coat_taken"), "{heard:?}");
    assert!(
        !heard
            .iter()
            .any(|n| n == "afield.skin" || n == "afield.take_hide"),
        "{heard:?}"
    );
}

#[test]
fn a_known_culprit_is_scorned_once_a_minute_and_sanctuary_carries_across_the_town() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let culprit = app.world.spawn(Transform::from_xyz(0.0, 0.0, -2.0)).id();
    let near = app.world.spawn(Transform::from_xyz(2.0, 0.0, -3.0)).id();
    let far = app.world.spawn(Transform::from_xyz(30.0, 0.0, -3.0)).id();
    let chapel = app.world.spawn(Transform::from_xyz(0.0, 0.0, -70.0)).id();
    app.update();
    let tell = |app: &mut App, kind: &str, actor: Entity, target: Option<Entity>| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target,
            item: "theft".into(),
            ..Default::default()
        });
    };
    let mut heard: Vec<String> = Vec::new();
    for i in 0..120 {
        match i {
            1 => tell(&mut app, "wary", culprit, Some(near)),
            30 => tell(&mut app, "wary", culprit, Some(near)),
            31 => tell(&mut app, "wary", culprit, Some(far)),
            40 => tell(&mut app, "shun", culprit, Some(near)),
            50 => tell(&mut app, "sanctuary", chapel, None),
            _ => {}
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("outcast"))
                .map(|c| c.name.clone()),
        );
    }
    let scorned = heard
        .iter()
        .filter(|n| *n == "outcast.spit" || *n == "outcast.hmph")
        .count();
    assert_eq!(
        scorned, 1,
        "once for the near one, the far one unheard: {heard:?}"
    );
    assert!(heard.contains(&"outcast.shun".to_string()), "{heard:?}");
    assert!(
        heard.contains(&"outcast.sanctuary".to_string()),
        "the knocker and bell carry 70 m: {heard:?}"
    );
}

#[test]
fn a_splint_set_by_story_and_by_hand_is_heard_once_and_a_mend_comes_from_the_smith() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let patient = app.world.spawn(Transform::from_xyz(-2.0, 0.0, -3.0)).id();
    let smith = app.world.spawn(Transform::from_xyz(4.0, 0.0, -3.0)).id();
    let fighter = app.world.spawn(Transform::from_xyz(1.0, 0.0, -3.0)).id();
    app.update();
    let tell = |app: &mut App, kind: &str, actor: Entity, target: Option<Entity>, item: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target,
            item: item.into(),
            ..Default::default()
        });
    };
    let mut heard: Vec<(String, f64)> = Vec::new();
    for frame in 0..240 {
        match frame {
            1 => {
                app.world.write_message(AnimationTrigger {
                    entity: patient,
                    name: "splint".into(),
                });
                tell(&mut app, "splinted", patient, None, "leg");
            }
            40 => tell(&mut app, "repaired", fighter, Some(smith), "mail shirt"),
            80 => tell(&mut app, "repaired", fighter, None, "sword"),
            120 => tell(&mut app, "gear_broke", fighter, None, "hunting bow"),
            _ => {}
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("tending"))
                .map(|c| (c.name.clone(), c.position.map_or(0.0, |p| p.x))),
        );
    }
    let count = |n: &str| heard.iter().filter(|(m, _)| m == n).count();
    assert_eq!(count("tending.splint"), 1, "one splint: {heard:?}");
    assert!(
        heard
            .iter()
            .any(|(n, x)| n == "tending.smith" && (*x - 4.0).abs() < 0.1),
        "the mend is at the smith's anvil: {heard:?}"
    );
    assert_eq!(count("tending.whetstone"), 1, "a blade honed: {heard:?}");
    assert_eq!(count("tending.broke"), 1, "the bow breaks: {heard:?}");
}

#[test]
fn a_letter_a_horse_and_spoiled_food_are_heard_and_loaded_dice_only_with_onlookers() {
    use engine_world::{Appearance, StoryEvent};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let hero = app
        .world
        .spawn((Appearance::default(), Transform::from_xyz(0.5, 0.0, -1.0)))
        .id();
    let lone = app
        .world
        .spawn((Appearance::default(), Transform::from_xyz(-7.0, 0.0, -1.0)))
        .id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -80.0)).id();
    app.update();
    let tell = |app: &mut App, kind: &str, actor: Entity| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            item: "bread".into(),
            ..Default::default()
        });
    };
    let mut heard: Vec<String> = Vec::new();
    for frame in 0..200 {
        match frame {
            1 => tell(&mut app, "letter_opened", hero),
            20 => tell(&mut app, "horse_bought", hero),
            40 => tell(&mut app, "spoiled", hero),
            // The same pack going off again at once is not heard twice.
            50 => tell(&mut app, "spoiled", hero),
            60 => tell(&mut app, "dice_loaded", lone),
            70 => tell(&mut app, "letter_opened", far),
            _ => {}
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("trifles"))
                .map(|c| c.name.clone()),
        );
    }
    let count = |n: &str| heard.iter().filter(|m| *m == n).count();
    assert_eq!(
        count("trifles.letter"),
        1,
        "the near letter only: {heard:?}"
    );
    assert_eq!(count("trifles.horse_bought"), 1, "{heard:?}");
    assert_eq!(count("trifles.spoiled"), 1, "once: {heard:?}");
    assert_eq!(
        count("trifles.dice_loaded"),
        0,
        "nobody to grumble: {heard:?}"
    );
}

#[test]
fn a_sailor_coiling_is_heard_loop_by_loop_and_its_thrown_line_lands_ahead() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut p = AnimationParams::default();
    p.set("coil_rope", 1.0);
    let sailor = app
        .world
        .spawn((p, Transform::from_xyz(1.0, 0.0, -1.0)))
        .id();
    let mut heard: Vec<(String, f64)> = Vec::new();
    for frame in 0..400 {
        if frame == 300 {
            app.world.write_message(AnimationTrigger {
                entity: sailor,
                name: "throw_line".into(),
            });
            app.world
                .get_mut::<AnimationParams>(sailor)
                .unwrap()
                .set("coil_rope", 0.0);
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("quay"))
                .map(|c| (c.name.clone(), c.position.map_or(0.0, |p| p.z))),
        );
    }
    let loops = heard.iter().filter(|(n, _)| n == "quay.coil").count();
    assert!(
        (4..=6).contains(&loops),
        "a loop every two seconds: {heard:?}"
    );
    assert!(
        heard.iter().any(|(n, z)| n == "quay.land" && *z < -4.0),
        "the line lands ahead of the sailor: {heard:?}"
    );
}

#[test]
fn a_soaked_walker_squelches_and_drips_and_a_dry_one_does_not() {
    use engine_world::{ContactKind, GroundContact, Statuses};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let soaked = app
        .world
        .spawn((
            Statuses {
                wet: 1.0,
                ..Default::default()
            },
            Transform::from_xyz(1.0, 0.0, -2.0),
        ))
        .id();
    let dry = app
        .world
        .spawn((Statuses::default(), Transform::from_xyz(-1.0, 0.0, -2.0)))
        .id();
    app.update();
    let mut heard: Vec<(String, f64)> = Vec::new();
    for frame in 0..150 {
        if frame % 15 == 0 {
            for (who, x) in [(soaked, 1.0), (dry, -1.0)] {
                app.world.write_message(GroundContact {
                    position: engine_core::math::DVec3::new(x, 0.0, -2.0),
                    normal: engine_core::math::Vec3::Y,
                    size: [0.1, 0.27],
                    yaw: 0.0,
                    load_kg: 75.0,
                    speed: 1.3,
                    kind: ContactKind::Foot,
                    surface: None,
                    entity: Some(who),
                });
            }
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("soaked"))
                .map(|c| (c.name.clone(), c.position.map_or(0.0, |p| p.x))),
        );
    }
    let squelches = heard.iter().filter(|(n, _)| n == "soaked.squelch").count();
    assert!(squelches >= 8, "every soaked step: {heard:?}");
    assert!(
        heard.iter().any(|(n, _)| n == "soaked.drip"),
        "drips: {heard:?}"
    );
    assert!(
        heard.iter().all(|(_, x)| *x > 0.0),
        "the dry one is quiet: {heard:?}"
    );
}

#[test]
fn a_thrown_brew_smashes_and_its_cloud_hisses_till_it_goes_and_a_drink_is_heard_once() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let hero = app.world.spawn(Transform::from_xyz(0.5, 0.0, -1.0)).id();
    app.update();
    let tell = |app: &mut App, kind: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(hero),
            item: "item.healing_draught".into(),
            ..Default::default()
        });
    };
    let mut cloud = None;
    let mut heard: Vec<String> = Vec::new();
    for frame in 0..400 {
        match frame {
            1 => {
                // The item's own use was heard: its drink isn't heard again.
                tell(&mut app, "use");
                tell(&mut app, "drank");
            }
            100 => tell(&mut app, "drank"),
            150 => {
                cloud = Some(
                    app.world
                        .spawn((
                            Name::new("sleeping draught cloud"),
                            Transform::from_xyz(0.0, 0.0, -6.0),
                        ))
                        .id(),
                )
            }
            300 => {
                app.world.despawn(cloud.take().unwrap());
            }
            _ => {}
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("brews"))
                .map(|c| c.name.clone()),
        );
    }
    let count = |n: &str| heard.iter().filter(|m| *m == n).count();
    assert_eq!(count("brews.drank"), 1, "{heard:?}");
    assert_eq!(count("brews.smash"), 1, "{heard:?}");
    let hiss = count("brews.cloud");
    assert!((1..=2).contains(&hiss), "five seconds of cloud: {heard:?}");
}

#[test]
fn a_body_knocked_down_is_heard_going_landing_and_getting_up_and_a_dead_one_is_not() {
    use engine_world::Died;
    use engine_world::animation::Ragdoll;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let floored = app
        .world
        .spawn((Ragdoll { weight: 0.0 }, Transform::from_xyz(1.0, 0.0, -3.0)))
        .id();
    let dead = app
        .world
        .spawn((
            Ragdoll { weight: 0.0 },
            Transform::from_xyz(-1.0, 0.0, -3.0),
        ))
        .id();
    app.update();
    let mut heard: Vec<(String, f64)> = Vec::new();
    for frame in 0..200 {
        if frame == 10 {
            app.world.write_message(Died {
                entity: dead,
                killer: None,
                cause: engine_world::DamageKind::Blunt,
                point: engine_core::math::DVec3::new(-1.0, 1.0, -3.0),
            });
            for who in [floored, dead] {
                app.world.get_mut::<Ragdoll>(who).unwrap().weight = 1.0;
            }
        }
        if frame == 130 {
            for who in [floored, dead] {
                app.world.get_mut::<Ragdoll>(who).unwrap().weight = 0.0;
            }
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("floored"))
                .map(|c| (c.name.clone(), c.position.map_or(0.0, |p| p.x))),
        );
    }
    let names: Vec<&str> = heard
        .iter()
        .filter(|(n, _)| n != "floored.groan")
        .map(|(n, _)| n.as_str())
        .collect();
    assert_eq!(
        names,
        ["floored.going", "floored.landed", "floored.up"],
        "{heard:?}"
    );
    assert!(
        heard.iter().all(|(_, x)| *x > 0.0),
        "the dead one is the aftermath's: {heard:?}"
    );
}

#[test]
fn a_fighter_grunts_into_a_heavy_swing_and_cries_out_when_hurt_and_a_wolf_does_not() {
    use engine_world::{Appearance, AttackPhase, AttackWindow, DamageEvent, DamageKind};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let man = app
        .world
        .spawn((
            Appearance::default(),
            AttackWindow::default(),
            Transform::from_xyz(1.0, 0.0, -3.0),
        ))
        .id();
    let wolf = app.world.spawn(Transform::from_xyz(-1.0, 0.0, -3.0)).id();
    app.update();
    let mut heard: Vec<String> = Vec::new();
    for frame in 0..60 {
        let phase = match frame {
            5 => Some(Some(AttackPhase::Windup)),
            15 => Some(Some(AttackPhase::Active)),
            20 => Some(Some(AttackPhase::Recovery)),
            30 => Some(None),
            _ => None,
        };
        if let Some(phase) = phase {
            let mut w = app.world.get_mut::<AttackWindow>(man).unwrap();
            w.phase = phase;
            w.name = "attack_heavy".into();
        }
        if frame == 40 {
            for (target, x) in [(man, 1.0), (wolf, -1.0)] {
                app.world.write_message(DamageEvent {
                    target,
                    amount: 30.0,
                    kind: DamageKind::Slash,
                    point: engine_core::math::DVec3::new(x, 1.2, -3.0),
                    impulse: engine_core::math::Vec3::ZERO,
                    source: None,
                });
            }
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("fight."))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(heard, ["fight.effort_heavy", "fight.cry"], "{heard:?}");
}

#[test]
fn a_miner_is_heard_strike_by_strike_and_a_chest_once() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let miner = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(2.0, 0.0, -2.0),
        ))
        .id();
    let thief = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-1.0, 0.0, -1.0),
        ))
        .id();
    app.update();
    let mut heard: Vec<String> = Vec::new();
    for frame in 0..180 {
        app.world
            .get_mut::<AnimationParams>(miner)
            .unwrap()
            .set("mine", if frame < 150 { 1.0 } else { 0.0 });
        if frame == 20 {
            app.world.write_message(AnimationTrigger {
                entity: thief,
                name: "open_chest".into(),
            });
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("delve"))
                .map(|c| c.name.clone()),
        );
    }
    let strikes = heard.iter().filter(|n| *n == "delve.strike").count();
    assert!((2..=3).contains(&strikes), "a strike a swing: {heard:?}");
    assert_eq!(
        heard.iter().filter(|n| *n == "delve.chest").count(),
        1,
        "{heard:?}"
    );
}

#[test]
fn a_fishers_sale_is_heard_and_only_guts_from_the_gutting_board_land() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let fisher = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -3.0),
        ))
        .id();
    let baker = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(3.0, 0.0, -3.0),
        ))
        .id();
    app.world
        .get_mut::<AnimationParams>(fisher)
        .unwrap()
        .set("chop", 1.0);
    app.update();
    let mut heard: Vec<String> = Vec::new();
    for frame in 0..30 {
        if frame == 2 {
            app.world.write_message(StoryEvent {
                kind: "fish_sale".into(),
                actor: Some(fisher),
                item: "fish".into(),
                amount: 10.0,
                ..Default::default()
            });
            for who in [fisher, baker] {
                app.world.write_message(AnimationTrigger {
                    entity: who,
                    name: "toss_scrap".into(),
                });
            }
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("landing"))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(heard, ["landing.sold", "landing.guts"], "{heard:?}");
}

#[test]
fn a_net_hung_on_the_rack_is_mended_there_and_a_walking_basket_creaks_but_a_still_one_not() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let fisher = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -3.0),
        ))
        .id();
    let mut basket = AnimationParams::default();
    basket.set("basket", 1.0);
    let walker = app
        .world
        .spawn((basket.clone(), Transform::from_xyz(-4.0, 0.0, 2.0)))
        .id();
    app.world
        .spawn((basket, Transform::from_xyz(3.0, 0.0, 2.0)));
    app.update();
    let mut names: Vec<String> = Vec::new();
    for frame in 0..120 {
        if frame == 2 {
            app.world.write_message(StoryEvent {
                kind: "net_hung".into(),
                actor: Some(fisher),
                item: "net".into(),
                ..Default::default()
            });
        }
        if frame == 10 {
            app.world
                .get_mut::<AnimationParams>(fisher)
                .unwrap()
                .set("mend", 1.0);
        }
        // 1.4 m/s along the quay.
        app.world.get_mut::<Transform>(walker).unwrap().translation =
            DVec3::new(-4.0 + frame as f64 * 1.4 / 30.0, 0.0, 2.0);
        app.update();
        names.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| !c.name.starts_with("bird") && !c.name.starts_with("foot"))
                .map(|c| c.name.clone()),
        );
    }
    assert!(names.iter().any(|n| n == "landing.net_hung"), "{names:?}");
    assert!(
        names.iter().any(|n| n == "trade.work.net_maker"),
        "{names:?}"
    );
    let steps = names.iter().filter(|n| *n == "haul.step").count();
    // 5.6 m walked: a creak every other stride, and none from the one standing.
    assert!((2..=4).contains(&steps), "{names:?}");
}

#[test]
fn a_spring_trap_is_heard_set_and_sprung_and_a_charges_fuse_fizzes_until_it_is_gone() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let hero = app.world.spawn(Transform::from_xyz(0.5, 0.0, -0.5)).id();
    let trap = app.world.spawn(Transform::from_xyz(0.0, 0.0, -3.0)).id();
    let charge = app.world.spawn(Transform::from_xyz(-3.0, 0.0, -4.0)).id();
    app.update();
    let mut names: Vec<String> = Vec::new();
    let mut fuse_after_gone = 0;
    let tell = |app: &mut App, kind: &str, target: Entity, item: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(hero),
            target: Some(target),
            item: item.into(),
            ..Default::default()
        });
    };
    for frame in 0..150 {
        match frame {
            2 => tell(&mut app, "device_set", trap, "item.spring_trap"),
            10 => tell(&mut app, "device_set", charge, "item.powder_charge"),
            30 => tell(&mut app, "device_sprung", hero, "item.spring_trap"),
            40 => tell(&mut app, "freed", hero, "item.spring_trap"),
            100 => {
                app.world.despawn(charge);
            }
            _ => {}
        }
        app.update();
        let now: Vec<String> = app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .map(|c| c.name.clone())
            .collect();
        if frame > 100 {
            fuse_after_gone += now.iter().filter(|n| *n == "tinker.fuse").count();
        }
        names.extend(now);
    }
    let count = |n: &str| names.iter().filter(|x| *x == n).count();
    assert_eq!(count("tinker.set"), 2, "{names:?}");
    assert_eq!(count("tinker.sprung.spring_trap"), 1, "{names:?}");
    assert_eq!(count("tinker.freed"), 1, "{names:?}");
    assert_eq!(count("stocks.freed"), 0, "{names:?}");
    assert!(count("tinker.fuse") >= 2, "{names:?}");
    assert_eq!(fuse_after_gone, 0, "{names:?}");
}

#[test]
fn a_smith_forging_is_heard_loop_by_loop_and_a_quench_once() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let smith = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -2.5),
        ))
        .id();
    // Standing by the forge, not working it: nothing.
    app.world.spawn((
        AnimationParams::default(),
        Transform::from_xyz(1.5, 0.0, -3.0),
    ));
    app.update();
    let mut heard: Vec<String> = Vec::new();
    for frame in 0..200 {
        app.world
            .get_mut::<AnimationParams>(smith)
            .unwrap()
            .set("forge", if frame < 150 { 1.0 } else { 0.0 });
        if frame == 160 {
            app.world.write_message(AnimationTrigger {
                entity: smith,
                name: "quench".into(),
            });
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("smithy"))
                .map(|c| c.name.clone()),
        );
    }
    let blows = heard.iter().filter(|n| *n == "smithy.blows").count();
    assert!(
        (2..=3).contains(&blows),
        "a loop of blows each 2.4 s while forging: {heard:?}"
    );
    assert_eq!(heard.last().map(String::as_str), Some("smithy.quench"));
    assert_eq!(heard.len(), blows + 1, "{heard:?}");
}

#[test]
fn a_snowball_is_heard_thrown_and_bursting_once_and_a_hit_brushed_off() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let thrower = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -6.0),
        ))
        .id();
    let target = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(1.0, 0.0, -1.0),
        ))
        .id();
    app.update();
    let mut heard: Vec<String> = Vec::new();
    let mut pieces: Vec<Entity> = Vec::new();
    for frame in 0..60 {
        for e in pieces.drain(..) {
            app.world.despawn(e);
        }
        if frame == 2 {
            app.world.write_message(AnimationTrigger {
                entity: thrower,
                name: "snowball".into(),
            });
        }
        // A miss bursting in the snow, drawn afresh for a few frames.
        if (10..16).contains(&frame) {
            for k in 0..3 {
                pieces.push(
                    app.world
                        .spawn((
                            Name::new("snow burst"),
                            Transform::from_xyz(-2.0 + 0.1 * k as f64, 0.2, -3.0),
                        ))
                        .id(),
                );
            }
        }
        if frame == 30 {
            app.world.write_message(StoryEvent {
                kind: "snowball".into(),
                actor: Some(thrower),
                target: Some(target),
                ..Default::default()
            });
            app.world.write_message(AnimationTrigger {
                entity: target,
                name: "flinch".into(),
            });
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("snow."))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(
        heard,
        ["snow.throw", "snow.burst", "snow.hit", "snow.brush"],
        "{heard:?}"
    );
}

#[test]
fn one_put_to_sleep_sleeps_after_a_moment_and_a_blow_jerks_it_awake() {
    use engine_world::{DamageEvent, DamageKind, MindEffect, MindKind};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let guard = app.world.spawn(Transform::from_xyz(1.0, 0.0, -3.0)).id();
    app.update();
    let mut heard: Vec<(usize, String)> = Vec::new();
    for frame in 0..400 {
        if frame == 1 {
            app.world.write_message(MindEffect {
                target: guard,
                kind: MindKind::Sleep,
                secs: 60.0,
                source: None,
            });
        }
        if frame == 300 {
            app.world.write_message(DamageEvent {
                target: guard,
                amount: 3.0,
                kind: DamageKind::Blunt,
                point: engine_core::math::DVec3::new(1.0, 1.0, -3.0),
                impulse: engine_core::math::Vec3::ZERO,
                source: None,
            });
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("sleep."))
                .map(|c| (frame, c.name.clone())),
        );
    }
    assert_eq!(heard.len(), 2, "{heard:?}");
    assert!(heard[0].0 > 20, "not at once: {heard:?}");
    assert!(heard[0].1 == "sleep.snore" || heard[0].1 == "sleep.breath");
    assert_eq!(heard[1], (300, "sleep.jerked_awake".to_string()));
}

#[test]
fn a_bucket_chain_hands_full_buckets_on_and_the_empties_back_hollow() {
    use engine_core::math::Quat;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let east = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    let west = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let mut body = |x: f32, z: f32, facing: Quat| {
        app.world
            .spawn((
                Transform::from_xyz(x as f64, 0.0, z as f64).with_rotation(facing),
                AnimationParams::default(),
            ))
            .id()
    };
    // At the well, the next up the full line turned to it, and two on the empty line.
    let well = body(-1.0, -3.0, east);
    let next = body(0.6, -3.0, west);
    let first_back = body(0.6, -4.4, east);
    let second_back = body(-1.0, -4.4, east);
    let set = |app: &mut App, e: Entity, name: &str, v: f32| {
        app.world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    app.update();
    let mut heard: Vec<(usize, String)> = Vec::new();
    for frame in 0..140 {
        match frame {
            1 => set(&mut app, well, "draw_water", 1.0),
            10 => {
                set(&mut app, well, "draw_water", 0.0);
                set(&mut app, well, "carry", 1.0);
            }
            20 => set(&mut app, next, "carry", 1.0),
            21 => app.world.get_mut::<Transform>(well).unwrap().rotation = west,
            40 => set(&mut app, well, "carry", 0.0),
            50 => {
                app.world.write_message(AnimationTrigger {
                    entity: next,
                    name: "throw".into(),
                });
            }
            80 => set(&mut app, next, "carry", 0.0),
            90 => set(&mut app, first_back, "carry", 1.0),
            100 => set(&mut app, second_back, "carry", 1.0),
            _ => {}
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("brigade."))
                .map(|c| (frame, c.name.clone())),
        );
    }
    let names: Vec<&str> = heard.iter().map(|h| h.1.as_str()).collect();
    assert_eq!(
        names,
        [
            "brigade.drawn",
            "brigade.taken",
            "brigade.taken",
            "brigade.heaved",
            "brigade.taken_empty",
            "brigade.taken_empty",
        ],
        "{heard:?}"
    );
}

#[test]
fn wild_birds_are_heard_pecking_dabbling_and_a_heron_striking_once() {
    use engine_world::animation::{AnimationParams, BodyRequest};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let bird = |app: &mut App, kind: Option<&str>, x: f64, z: f64, swim: bool| {
        let mut p = AnimationParams::default();
        p.set("fly", 0.0);
        p.set("peck", 0.0);
        p.set("swim", if swim { 1.0 } else { 0.0 });
        let mut e = app.world.spawn((p, Transform::from_xyz(x, 0.0, z)));
        if let Some(k) = kind {
            e.insert(BodyRequest::new(k));
        }
        e.id()
    };
    let finch = bird(&mut app, None, 2.0, -2.0, false);
    let duck = bird(&mut app, Some("mallard"), -3.0, -8.0, true);
    let heron = bird(&mut app, Some("heron"), 5.0, -9.0, false);
    let peck = |app: &mut App, e: Entity, v: f32| {
        app.world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set("peck", v);
    };
    app.update();
    let mut heard: Vec<(usize, String)> = Vec::new();
    for frame in 0..150 {
        match frame {
            1 => peck(&mut app, finch, 1.0),
            10 => {
                peck(&mut app, duck, 1.0);
                peck(&mut app, heron, 1.0);
            }
            31 => peck(&mut app, heron, 0.0),
            100 => peck(&mut app, duck, 0.0),
            _ => {}
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("feeding."))
                .map(|c| (frame, c.name.clone())),
        );
    }
    let count = |n: &str| heard.iter().filter(|h| h.1 == n).count();
    assert!(count("feeding.peck") >= 2, "{heard:?}");
    assert_eq!(count("feeding.strike"), 1, "{heard:?}");
    assert_eq!(count("feeding.dip"), 1, "{heard:?}");
    assert!(count("feeding.sift") >= 1, "{heard:?}");
    assert_eq!(count("feeding.up"), 1, "{heard:?}");
    let up = heard.iter().find(|h| h.1 == "feeding.up").unwrap().0;
    assert_eq!(up, 100);
}

#[test]
fn takedowns_are_heard_once_per_pair_and_a_lone_attacker_on_its_own() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let guard = app.world.spawn(Transform::from_xyz(4.0, 0.0, 0.0)).id();
    let thief = app.world.spawn(Transform::from_xyz(3.55, 0.0, 0.0)).id();
    let heard = |app: &mut App, sent: &[(Entity, &str)]| {
        for &(entity, name) in sent {
            app.world.write_message(AnimationTrigger {
                entity,
                name: name.into(),
            });
        }
        let mut n = Vec::new();
        // The attacker's breath waits for its victim (0.3 s): about 15 frames.
        for _ in 0..20 {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("takedown"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    // A choke pair: the struggle carries it, the attacker's breath is not heard twice.
    assert_eq!(
        heard(&mut app, &[(thief, "takedown_choke"), (guard, "choked")]),
        vec!["takedown.choked".to_string()]
    );
    // The dagger is the attacker's own, so a lethal pair is heard from both.
    let mut lethal = heard(
        &mut app,
        &[(thief, "takedown_lethal"), (guard, "stabbed_from_behind")],
    );
    lethal.sort();
    assert_eq!(lethal, vec!["takedown.lethal", "takedown.stabbed"]);
    // An attacker whose victim sends nothing is still heard.
    assert_eq!(
        heard(&mut app, &[(thief, "takedown_knockout")]),
        vec!["takedown.knockout".to_string()]
    );
    // Not a takedown.
    assert!(heard(&mut app, &[(guard, "knocked_out")]).is_empty());
}

#[test]
fn a_feint_is_heard_once_and_a_rat_washing_only_close() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let fighter = app.world.spawn(Transform::from_xyz(4.0, 0.0, 0.0)).id();
    let near_rat = app.world.spawn(Transform::from_xyz(1.0, 0.0, 0.0)).id();
    let far_rat = app.world.spawn(Transform::from_xyz(12.0, 0.0, 0.0)).id();
    let heard = |app: &mut App, sent: &[(Entity, &str)], frames: usize| {
        let mut n = Vec::new();
        for i in 0..frames {
            // Sent on each of the first frames, as a wind-up held over several frames would.
            if i < 3 {
                for &(entity, name) in sent {
                    app.world.write_message(AnimationTrigger {
                        entity,
                        name: name.into(),
                    });
                }
            }
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| {
                        c.name == "feint" || c.name == "get_up" || c.name.starts_with("rat")
                    })
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    assert_eq!(heard(&mut app, &[(fighter, "feint")], 20), vec!["feint"]);
    // Coming round: one get-up however many frames it is told.
    assert_eq!(
        heard(&mut app, &[(fighter, "get_up_front")], 20),
        vec!["get_up"]
    );
    assert_eq!(
        heard(&mut app, &[(near_rat, "groom"), (far_rat, "groom")], 1),
        vec!["rat.groom"]
    );
}

#[test]
fn the_church_service_is_heard_bell_hymn_knees_and_amen() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let priest = app.world.spawn(Transform::from_xyz(10.0, 0.0, 0.0)).id();
    let heard = |app: &mut App, kind: &str, step: f64| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: (kind == "service").then_some(priest),
            place: "town.church".into(),
            amount: step,
            ..Default::default()
        });
        let mut n = Vec::new();
        for _ in 0..3 {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("service") || c.name == "bell")
                    .map(|c| c.name.clone()),
            );
        }
        n.sort();
        n
    };
    // The bell before anything: where the priest is, as the church has no room here.
    assert!(heard(&mut app, "service", 0.0).is_empty());
    assert_eq!(heard(&mut app, "church_bell", 1.0), vec!["bell"]);
    assert_eq!(
        heard(&mut app, "service", 2.0),
        vec!["service.hymn", "service.stand"]
    );
    assert_eq!(heard(&mut app, "service", 3.0), vec!["service.kneel"]);
    assert_eq!(heard(&mut app, "service", 6.0), vec!["service.amen"]);
    // Not the service.
    assert!(heard(&mut app, "sermon", 0.0).is_empty());
}

#[test]
fn chests_lids_and_hidden_bodies_are_heard_and_a_found_body_cried_at() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let chest = app.world.spawn(Transform::from_xyz(3.0, 0.0, 0.0)).id();
    let hero = app.world.spawn(Transform::from_xyz(2.3, 0.0, 0.0)).id();
    let finder = app.world.spawn(Transform::from_xyz(-6.0, 0.0, 0.0)).id();
    let told = |app: &mut App, kind: &str, actor: Entity, target: Entity, item: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(actor),
            target: Some(target),
            item: item.into(),
            amount: 1.0,
            ..Default::default()
        });
        let mut n = Vec::new();
        for _ in 0..15 {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("delve") || c.name.starts_with("fright"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    assert_eq!(
        told(&mut app, "lid_opened", hero, chest, ""),
        vec!["delve.lid_up"]
    );
    assert_eq!(
        told(&mut app, "hid_body", hero, chest, "dead"),
        vec!["delve.body_hidden"]
    );
    assert_eq!(
        told(&mut app, "lid_shut", hero, chest, ""),
        vec!["delve.lid_shut"]
    );
    // The opening clip already creaks the lid up: its story is not heard twice.
    app.world.write_message(AnimationTrigger {
        entity: hero,
        name: "open_chest".into(),
    });
    assert!(
        !told(&mut app, "lid_opened", hero, chest, "")
            .iter()
            .any(|c| c == "delve.lid_up")
    );
    let cried = told(&mut app, "found_body", chest, finder, "blood");
    assert_eq!(cried, vec!["fright.gasp"]);
}

#[test]
fn a_frame_raising_is_heard_heave_by_heave_and_upright() {
    use engine_world::StoryEvent;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let master = app.world.spawn(Transform::from_xyz(8.0, 0.0, 0.0)).id();
    let told = |app: &mut App, kind: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(master),
            place: "town.home.smith".into(),
            ..Default::default()
        });
        let mut n = Vec::new();
        for _ in 0..2 {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("raising"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    assert_eq!(told(&mut app, "heave"), vec!["raising.heave"]);
    assert_eq!(told(&mut app, "heave"), vec!["raising.heave"]);
    assert_eq!(told(&mut app, "raised"), vec!["raising.raised"]);
    assert!(told(&mut app, "raising").is_empty());
}

#[test]
fn a_trap_laid_by_hand_is_the_clips_and_a_caged_body_shakes_its_bars() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let trapper = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(3.0, 0.0, 0.0),
        ))
        .id();
    let trap = app.world.spawn(Transform::from_xyz(3.0, 0.0, -1.0)).id();
    let heard = |app: &mut App, frames: usize| {
        let mut n = Vec::new();
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| {
                        ["trap.", "cage.", "tinker."]
                            .iter()
                            .any(|p| c.name.starts_with(p))
                    })
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    app.world.write_message(AnimationTrigger {
        entity: trapper,
        name: "set_device".into(),
    });
    assert_eq!(heard(&mut app, 2), vec!["trap.lay"]);
    // The game's own word for the same trap, as it is armed: its works were the clip's.
    app.world.write_message(StoryEvent {
        kind: "device_set".into(),
        actor: Some(trapper),
        target: Some(trap),
        item: "item.spring_trap".into(),
        ..Default::default()
    });
    assert!(heard(&mut app, 2).is_empty());
    // Someone else's trap set with no clip is heard as before.
    let other = app.world.spawn(Transform::from_xyz(-3.0, 0.0, 0.0)).id();
    app.world.write_message(StoryEvent {
        kind: "device_set".into(),
        actor: Some(other),
        target: Some(trap),
        item: "item.spring_trap".into(),
        ..Default::default()
    });
    assert_eq!(heard(&mut app, 2), vec!["tinker.set"]);
    // Caged: the bars shaken a moment later, once a loop.
    app.world
        .get_mut::<AnimationParams>(trapper)
        .expect("params")
        .set("caged", 1.0);
    let shaken = heard(&mut app, 60);
    assert_eq!(shaken, vec!["cage.shaken"]);
}

#[test]
fn a_supersonic_body_booms_once_when_its_cone_sweeps_over_and_a_slow_one_never() {
    use engine_world::physics::{Collider, ColliderShape, Velocity};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let jet = |app: &mut App, x: f64, speed: f32| {
        app.world
            .spawn((
                Transform::from_xyz(x, 1_000.0, 0.0),
                Velocity {
                    linear: Vec3::new(speed, 0.0, 0.0),
                    angular: Vec3::ZERO,
                },
                Collider {
                    shape: ColliderShape::Cuboid {
                        half_extents: Vec3::new(9.0, 2.0, 5.0),
                    },
                    ..Default::default()
                },
            ))
            .id()
    };
    let fast = jet(&mut app, 1_500.0, 680.0);
    let slow = jet(&mut app, 1_500.0, 300.0);
    let mut booms = 0;
    for _ in 0..90 {
        for (e, v) in [(fast, 680.0), (slow, 300.0)] {
            app.world
                .get_mut::<Transform>(e)
                .expect("body")
                .translation
                .x += v / 30.0;
        }
        app.update();
        booms += app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name == "sonic_boom")
            .count();
    }
    assert_eq!(booms, 1);
}

#[test]
fn sheets_go_on_only_while_a_storm_brews_and_a_body_dumped_in_a_chest_lands_once() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let who = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(3.0, 0.0, 0.0),
        ))
        .id();
    let body = app.world.spawn(Transform::from_xyz(3.0, 0.0, 0.0)).id();
    let heard = |app: &mut App, frames: usize| {
        let mut n = Vec::new();
        for _ in 0..frames {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| {
                        ["batten.", "carry.", "delve."]
                            .iter()
                            .any(|p| c.name.starts_with(p))
                    })
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    let trigger = |app: &mut App, e: Entity, name: &str| {
        app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    };
    // A worker packing up on a quiet day is not sheeting anything.
    trigger(&mut app, who, "pack_in");
    assert!(heard(&mut app, 2).is_empty());
    app.world.write_message(StoryEvent {
        kind: "storm_coming".into(),
        amount: 2.0,
        ..Default::default()
    });
    app.update();
    trigger(&mut app, who, "pack_in");
    assert_eq!(heard(&mut app, 2), vec!["batten.sheet_on"]);
    // Lifted, carried a while, dumped into a chest the game then tells of: one landing.
    trigger(&mut app, who, "lift_body");
    trigger(&mut app, body, "lifted");
    assert_eq!(heard(&mut app, 2), vec!["carry.lift_body"]);
    app.world
        .get_mut::<AnimationParams>(who)
        .expect("params")
        .set("carrying_body", 1.0);
    assert_eq!(heard(&mut app, 100), vec!["carry.carrying_body"]);
    app.world
        .get_mut::<AnimationParams>(who)
        .expect("params")
        .set("carrying_body", 0.0);
    trigger(&mut app, who, "dump_body");
    assert_eq!(heard(&mut app, 2), vec!["carry.dump_body"]);
    app.world.write_message(StoryEvent {
        kind: "hid_body".into(),
        actor: Some(who),
        target: Some(body),
        item: "out_cold".into(),
        ..Default::default()
    });
    assert!(heard(&mut app, 2).is_empty());
}

#[test]
fn a_fast_body_is_heard_rushing_once_and_slow_small_or_ridden_ones_are_not() {
    use engine_world::physics::{Collider, ColliderShape, Velocity};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let body = |app: &mut App, at: DVec3, speed: f32, shape: ColliderShape| {
        app.world
            .spawn((
                Transform::from_translation(at),
                Velocity {
                    linear: Vec3::new(0.0, -speed, 0.0),
                    angular: Vec3::ZERO,
                },
                Collider {
                    shape,
                    ..Default::default()
                },
            ))
            .id()
    };
    let ship = ColliderShape::Cylinder {
        radius: 4.5,
        half_height: 25.0,
    };
    let falling = body(&mut app, DVec3::new(300.0, 900.0, 0.0), 80.0, ship.clone());
    let slow = body(&mut app, DVec3::new(-300.0, 900.0, 0.0), 20.0, ship.clone());
    let arrow = ColliderShape::Capsule {
        radius: 0.01,
        half_height: 0.35,
    };
    let small = body(&mut app, DVec3::new(0.0, 20.0, 10.0), 60.0, arrow);
    // The listener's own ship: riding it, its rush is its cabin's business.
    body(&mut app, DVec3::new(0.0, 1.7, 0.0), 80.0, ship);
    let mut cues = 0;
    for _ in 0..60 {
        for (e, v) in [(falling, 80.0), (slow, 20.0), (small, 60.0)] {
            app.world
                .get_mut::<Transform>(e)
                .expect("body")
                .translation
                .y -= v / 30.0;
        }
        app.update();
        cues += app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name == "rushing_air")
            .count();
    }
    assert_eq!(cues, 1);
}

#[test]
fn covering_heads_in_the_rain_cries_out_a_few_times_but_not_for_those_already_covered() {
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut covered = AnimationParams::default();
    covered.set("cover_head", 1.0);
    // Already covering when first seen: never cries out.
    for k in 0..10 {
        app.world.spawn((
            covered.clone(),
            Transform::from_xyz(3.0 + k as f64, 0.0, -2.0),
        ));
    }
    let people: Vec<Entity> = (0..20)
        .map(|k| {
            app.world
                .spawn((
                    AnimationParams::default(),
                    Transform::from_xyz(-3.0 - k as f64, 0.0, 2.0),
                ))
                .id()
        })
        .collect();
    let mut cries = 0;
    for frame in 0..240 {
        if frame == 10 {
            for &e in &people {
                app.world
                    .get_mut::<AnimationParams>(e)
                    .expect("params")
                    .set("cover_head", 1.0);
            }
        }
        app.update();
        cries += app
            .world
            .resource::<Messages<AudioCue>>()
            .iter_current_update_messages()
            .filter(|c| c.name.starts_with("rain."))
            .count();
    }
    // Twenty caught at once: some cry out, at most a handful in a few seconds.
    assert!((1..=5).contains(&cries), "{cries}");
}

#[test]
fn a_pebble_lands_where_its_noise_is_and_a_far_lamp_goes_out_unheard() {
    use engine_world::{NoiseEvent, StoryEvent};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(1.0, 1.0, -1.0)).id();
    let far = app.world.spawn(Transform::from_xyz(60.0, 1.0, 0.0)).id();
    let landed = |app: &mut App, radius: f32| {
        app.world.write_message(StoryEvent {
            kind: "stone_landed".into(),
            item: "hard".into(),
            amount: f64::from(radius),
            ..Default::default()
        });
    };
    app.world.write_message(NoiseEvent {
        position: DVec3::new(-5.0, 0.0, -8.0),
        radius: 18.0,
        source: None,
    });
    landed(&mut app, 18.0);
    // A story with no noise of its radius: nowhere to put it.
    landed(&mut app, 12.0);
    for (lamp, kind) in [
        (near, "lamp_doused"),
        (far, "lamp_doused"),
        (near, "lamp_lit"),
    ] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            target: Some(lamp),
            item: "candle".into(),
            ..Default::default()
        });
    }
    let mut heard = Vec::new();
    for _ in 0..10 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("stealth."))
                .map(|c| c.name.clone()),
        );
    }
    heard.sort();
    assert_eq!(heard, ["stealth.doused", "stealth.lit", "stealth.stone"]);
}

#[test]
fn a_blow_of_power_strikes_the_ground_not_a_bomb_and_a_blast_is_still_a_blast() {
    use engine_world::{NoiseEvent, StoryEvent, WorldImpulse};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let awakened = app.world.spawn(Transform::default()).id();
    let felt = app.world.spawn(Transform::default()).id();
    let far = app.world.spawn(Transform::default()).id();
    let impulse = |center: DVec3, energy_j: f32, source| WorldImpulse {
        center,
        radius: 5.0,
        strength: 10.0,
        energy_j,
        heat_c: 0.0,
        source,
    };
    app.world
        .write_message(impulse(DVec3::new(4.0, 0.3, -4.0), 150e3, Some(awakened)));
    app.world.write_message(StoryEvent {
        kind: "power_seen".into(),
        actor: Some(awakened),
        item: "awakened".into(),
        amount: 150e3,
        ..Default::default()
    });
    // A Felt swing: no energy, and the game's noise at its foot.
    app.world.write_message(WorldImpulse {
        radius: 2.5,
        strength: 6.5,
        ..impulse(DVec3::new(-2.0, 0.3, -2.0), 0.0, Some(felt))
    });
    app.world.write_message(NoiseEvent {
        position: DVec3::new(-2.0, 0.0, -2.0),
        radius: 4.0,
        source: Some(felt),
    });
    // An Ascendant's blow too far off to hear.
    app.world
        .write_message(impulse(DVec3::new(600.0, 0.3, 0.0), 1.0e6, Some(far)));
    app.world.write_message(StoryEvent {
        kind: "power_seen".into(),
        actor: Some(far),
        item: "ascendant".into(),
        amount: 1.0e6,
        ..Default::default()
    });
    // A barrel going up: still an explosion.
    app.world
        .write_message(impulse(DVec3::new(-30.0, 0.5, -30.0), 250e3, None));
    let mut heard = Vec::new();
    for _ in 0..5 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("power.") || c.name == "explosion")
                .map(|c| c.name.clone()),
        );
    }
    heard.sort();
    assert_eq!(heard, ["explosion", "power.awakened", "power.felt"]);
}

#[test]
fn a_felled_tree_is_heard_going_over_and_crashing_but_an_old_burning_log_is_not() {
    use engine_world::{Combustible, NoiseEvent, WorldImpulse};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let old = app
        .world
        .spawn((Transform::from_xyz(5.0, 0.0, 0.0), Combustible::default()))
        .id();
    app.update();
    let tree = app
        .world
        .spawn((
            Transform::from_xyz(-6.0, 0.5, -10.0),
            Combustible::default(),
        ))
        .id();
    for (who, radius) in [(tree, 62.0), (old, 62.0)] {
        app.world.write_message(NoiseEvent {
            position: DVec3::new(-6.0, 0.5, -10.0),
            radius,
            source: Some(who),
        });
    }
    let mut heard = Vec::new();
    let listen = |app: &mut App, heard: &mut Vec<String>| {
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("tree.") || c.name == "explosion")
                .map(|c| c.name.clone()),
        );
    };
    for i in 0..20 {
        let angle = 0.02 + 0.07 * i as f32;
        app.world.get_mut::<Transform>(tree).unwrap().rotation =
            Quat::from_axis_angle(Vec3::Z, angle);
        app.update();
        listen(&mut app, &mut heard);
    }
    app.world.write_message(WorldImpulse {
        center: DVec3::new(-16.0, 0.0, -10.0),
        radius: 6.0,
        strength: 3.0 + 5.0 * 0.8,
        energy_j: 0.0,
        heat_c: 0.0,
        source: Some(tree),
    });
    app.world.write_message(NoiseEvent {
        position: DVec3::new(-12.0, 0.0, -10.0),
        radius: 60.0 + 120.0 * 0.8,
        source: Some(tree),
    });
    for _ in 0..3 {
        app.update();
        listen(&mut app, &mut heard);
    }
    assert_eq!(heard, ["tree.falling", "tree.crash"]);
}

#[test]
fn a_spell_landing_and_a_wall_giving_way_are_not_bangs_but_a_keg_still_is() {
    use engine_world::{NoiseEvent, SpellCue, WorldImpulse};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let caster = app.world.spawn(Transform::default()).id();
    let spell_at = DVec3::new(-4.0, 0.0, -7.0);
    app.world.write_message(WorldImpulse {
        center: spell_at,
        radius: 3.2,
        strength: 9.0,
        energy_j: 0.0,
        heat_c: 0.0,
        source: Some(caster),
    });
    let wall = DVec3::new(9.0, 2.0, -12.0);
    app.world.write_message(NoiseEvent {
        position: wall,
        radius: 30.0,
        source: None,
    });
    app.world.write_message(WorldImpulse {
        center: wall,
        radius: 4.5,
        strength: 6.2,
        energy_j: 0.0,
        heat_c: 0.0,
        source: None,
    });
    app.world.write_message(WorldImpulse {
        center: DVec3::new(-18.0, 0.5, -24.0),
        radius: 6.0,
        strength: 40.0,
        energy_j: 250_000.0,
        heat_c: 900.0,
        source: None,
    });
    let mut heard = Vec::new();
    for frame in 0..5 {
        // The spell's look comes a frame after its push of air.
        if frame == 1 {
            app.world.write_message(SpellCue::Impact {
                at: spell_at,
                normal: Vec3::Y,
                look: "frost".into(),
                scale: 1.0,
                color: [0.6, 0.8, 1.0],
            });
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("collapse.") || c.name == "explosion")
                .map(|c| c.name.clone()),
        );
    }
    heard.sort();
    assert_eq!(heard, ["collapse.giving_way", "explosion"]);
}

#[test]
fn a_whistling_arrow_howls_in_flight_a_fire_arrow_burns_and_a_water_arrow_bursts() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let arrow = |app: &mut App, name: &str, x: f64| {
        app.world
            .spawn((
                Name::new(name.to_string()),
                Transform::from_xyz(x, 1.5, -5.0),
            ))
            .id()
    };
    let whistle = arrow(&mut app, "Whistling arrows arrow", -20.0);
    let fire = arrow(&mut app, "Fire arrows arrow", 2.0);
    app.world.spawn((
        Transform::default(),
        engine_render::PointLight::default(),
        ChildOf(fire),
    ));
    let water = arrow(&mut app, "Water arrows arrow", 4.0);
    let plain = arrow(&mut app, "Arrows arrow", 6.0);
    let mut heard = Vec::new();
    for frame in 0..12 {
        for e in [whistle, water, plain] {
            if let Some(mut t) = app.world.get_mut::<Transform>(e) {
                t.translation.x += 0.8;
            }
        }
        if frame == 8 {
            app.world.despawn(water);
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("arrow."))
                .map(|c| c.name.clone()),
        );
    }
    heard.sort();
    assert_eq!(heard, ["arrow.burst", "arrow.flame", "arrow.whistle"]);
}

#[test]
fn a_sleeper_is_heard_lying_down_and_getting_up_and_one_shaken_awake_gasps_not_the_waker() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let sleep = |v: f32| {
        let mut p = AnimationParams::default();
        p.set("sleep", v);
        p
    };
    let up = app
        .world
        .spawn((sleep(0.0), Transform::from_xyz(2.0, 0.0, -2.0)))
        .id();
    let abed = app
        .world
        .spawn((sleep(1.0), Transform::from_xyz(-2.0, 0.0, -2.0)))
        .id();
    let waker = app.world.spawn(Transform::from_xyz(-1.5, 0.0, -1.5)).id();
    let mut heard: Vec<String> = Vec::new();
    for f in 0..240 {
        if f == 10 {
            app.world
                .get_mut::<AnimationParams>(up)
                .unwrap()
                .set("sleep", 1.0);
        }
        if f == 20 {
            app.world
                .get_mut::<AnimationParams>(abed)
                .unwrap()
                .set("sleep", 0.0);
            app.world.write_message(StoryEvent {
                kind: "woke".into(),
                actor: Some(waker),
                target: Some(abed),
                item: "shaken".into(),
                ..Default::default()
            });
        }
        if f == 150 {
            app.world
                .get_mut::<AnimationParams>(up)
                .unwrap()
                .set("sleep", 0.0);
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .map(|c| c.name.clone())
                .filter(|n| n.starts_with("sleep.") || n.starts_with("brews.")),
        );
    }
    let n = |name: &str| heard.iter().filter(|h| *h == name).count();
    assert_eq!(n("sleep.lay_down"), 1, "{heard:?}");
    assert_eq!(n("sleep.shaken_up"), 1, "{heard:?}");
    assert_eq!(n("sleep.got_up"), 1, "{heard:?}");
    assert_eq!(
        n("brews.woke"),
        0,
        "the gasp is the sleeper's, not the waker's: {heard:?}"
    );
}

#[test]
fn takedowns_from_above_in_bed_and_gone_wrong_are_heard() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let heard = |app: &mut App, pair: &[(&str, &str)]| -> Vec<String> {
        let a = app.world.spawn(Transform::from_xyz(2.0, 0.0, -2.3)).id();
        let v = app.world.spawn(Transform::from_xyz(2.0, 0.0, -2.0)).id();
        for &(attack, struck) in pair {
            app.world.write_message(AnimationTrigger {
                entity: a,
                name: attack.into(),
            });
            app.world.write_message(AnimationTrigger {
                entity: v,
                name: struck.into(),
            });
        }
        let mut out = Vec::new();
        for _ in 0..20 {
            app.update();
            out.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("takedown"))
                    .map(|c| c.name.clone()),
            );
        }
        out.sort();
        out
    };
    assert_eq!(
        heard(&mut app, &[("takedown_smother", "smothered")]),
        vec!["takedown.smothered".to_string()]
    );
    assert_eq!(
        heard(&mut app, &[("takedown_drop", "dropped_on")]),
        vec!["takedown.dropped_on".to_string()]
    );
    // The elbow in the attacker's belly is its own.
    assert_eq!(
        heard(&mut app, &[("takedown_choke_broken", "broke_choke")]),
        vec![
            "takedown.broke_choke".to_string(),
            "takedown.choke_broken".to_string()
        ]
    );
}

#[test]
fn lying_flat_crawling_and_found_in_the_hay_are_heard() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.world.spawn((
        Name::new("halfbell hay"),
        Transform::from_xyz(3.0, 0.0, -2.0),
    ));
    let who = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(1.0, 0.0, -2.0),
        ))
        .id();
    let mut heard: Vec<String> = Vec::new();
    for f in 0..150 {
        let t = f as f32 / 30.0;
        let proned = ((t - 0.2) / 1.3).clamp(0.0, 1.0);
        app.world
            .get_mut::<AnimationParams>(who)
            .unwrap()
            .set("proned", proned);
        if f == 140 {
            app.world.write_message(StoryEvent {
                kind: "found_hiding".into(),
                target: Some(who),
                item: "hay".into(),
                ..Default::default()
            });
        }
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .map(|c| c.name.clone())
                .filter(|n| n.starts_with("crawl")),
        );
    }
    assert_eq!(heard, ["crawl.down", "crawl.found_in_hay"], "{heard:?}");
}

#[test]
fn magic_wind_is_heard_as_air_a_gust_by_its_breath_and_a_wall_as_one_voice() {
    use engine_world::magic::{SpellLook, SpellRole};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let spells = |app: &mut App| {
        let mut n = Vec::new();
        for _ in 0..2 {
            app.update();
            let msgs = app.world.resource::<Messages<AudioCue>>();
            n.extend(
                msgs.iter_current_update_messages()
                    .filter(|c| c.name.starts_with("spell"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    // A wall of wind in six pieces 1.5 m apart, 5 m off: one voice, not six, and no hum.
    for i in 0..6 {
        app.world.spawn((
            SpellLook {
                look: "windwall".into(),
                role: SpellRole::Wall,
                ..Default::default()
            },
            Transform::from_xyz(-3.75 + 1.5 * i as f64, 0.1, 5.0),
        ));
    }
    assert_eq!(spells(&mut app), vec!["spell.air".to_string()]);
    // A gust breathed from the hands is heard by the `Gust` magic spawns for it.
    app.world
        .spawn((Name::new("Gust"), Transform::from_xyz(-4.0, 1.4, 1.0)));
    assert_eq!(spells(&mut app), vec!["spell.air.gust".to_string()]);
    assert!(spells(&mut app).is_empty());
}

#[test]
fn a_body_patted_down_for_its_purse_is_heard_from_the_thief_only() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let body = app.world.spawn(Transform::from_xyz(0.5, 0.0, -2.5)).id();
    let thief = app.world.spawn(Transform::from_xyz(1.0, 0.0, -2.4)).id();
    for (who, name) in [(thief, "pat_down"), (body, "patted_down")] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    let mut heard = Vec::new();
    for _ in 0..3 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("rescue"))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(heard, vec!["rescue.pat_down".to_string()]);
}

#[test]
fn a_double_take_placating_and_a_knife_held_out_are_heard() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let a = app
        .world
        .spawn((
            Transform::from_xyz(1.0, 0.0, -3.0),
            AnimationParams::default(),
        ))
        .id();
    let b = app
        .world
        .spawn((
            Transform::from_xyz(-1.0, 0.0, -6.0),
            AnimationParams::default(),
        ))
        .id();
    let heard = |app: &mut App, frames: usize| {
        let mut n = Vec::new();
        for _ in 0..frames {
            app.update();
            n.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("wary"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    app.world.write_message(AnimationTrigger {
        entity: a,
        name: "double_take".into(),
    });
    assert_eq!(heard(&mut app, 2), vec!["wary.double_take".to_string()]);
    app.world
        .get_mut::<AnimationParams>(a)
        .unwrap()
        .set("placate", 1.0);
    app.world
        .get_mut::<AnimationParams>(b)
        .unwrap()
        .set("menace", 0.8);
    let mut got = heard(&mut app, 2);
    got.sort();
    assert_eq!(
        got,
        vec!["wary.menace".to_string(), "wary.placate".to_string()]
    );
    // Held, nothing more at once; let go, nothing.
    assert!(heard(&mut app, 3).is_empty());
    app.world
        .get_mut::<AnimationParams>(a)
        .unwrap()
        .set("placate", 0.0);
    app.world
        .get_mut::<AnimationParams>(b)
        .unwrap()
        .set("menace", 0.0);
    assert!(heard(&mut app, 3).is_empty());
}

#[test]
fn a_noise_heard_and_nothing_found_are_heard_but_not_caught_twice_at_once() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app
        .world
        .spawn((
            Transform::from_xyz(1.0, 0.0, -4.0),
            AnimationParams::default(),
        ))
        .id();
    let far = app
        .world
        .spawn((
            Transform::from_xyz(0.0, 0.0, -60.0),
            AnimationParams::default(),
        ))
        .id();
    let heard = |app: &mut App, frames: usize| {
        let mut n = Vec::new();
        for _ in 0..frames {
            app.update();
            n.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("wary"))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    let say = |app: &mut App, kind: &str, who: Entity| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(who),
            item: "footstep".into(),
            ..Default::default()
        });
    };
    say(&mut app, "heard_noise", near);
    say(&mut app, "heard_noise", far);
    assert_eq!(heard(&mut app, 2), vec!["wary.heard".to_string()]);
    // Caught again at once: not heard twice.
    say(&mut app, "heard_noise", near);
    assert!(heard(&mut app, 2).is_empty());
    say(&mut app, "looked_about", near);
    assert_eq!(heard(&mut app, 2), vec!["wary.nothing_there".to_string()]);
}

#[test]
fn a_creek_the_terrain_reports_is_heard_beside_it_and_not_from_afar() {
    use engine_core::math::DVec2;
    use engine_world::terrain::{CreekPoint, CreekQuery, CreekReach, CreekSample, Creeks};
    struct One(CreekReach);
    impl CreekQuery for One {
        fn nearest(&self, _p: DVec3, _within_m: f32) -> Option<CreekSample> {
            None
        }
        fn reaches(&self, lo: DVec2, hi: DVec2, out: &mut Vec<CreekReach>) {
            if self
                .0
                .points
                .iter()
                .any(|p| (lo.x..=hi.x).contains(&p.at.x) && (lo.y..=hi.y).contains(&p.at.z))
            {
                out.push(self.0.clone());
            }
        }
    }
    let reach = CreekReach {
        id: 7,
        order: 1,
        points: (0..5)
            .map(|i| CreekPoint {
                at: DVec3::new(-20.0 + i as f64 * 10.0, 0.0 - i as f64 * 0.5, -4.0),
                width_m: 1.1,
                depth_m: 0.25,
                flow_m3_s: 0.12,
            })
            .collect(),
    };
    let mut app = app();
    app.insert_resource(Creeks(std::sync::Arc::new(One(reach))));
    let me = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(
        app.world
            .resource::<engine_audio::creeks::CreekVoices>()
            .heard(),
        1
    );
    *app.world.get_mut::<Transform>(me).unwrap() = Transform::from_xyz(0.0, 1.7, 400.0);
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(
        app.world
            .resource::<engine_audio::creeks::CreekVoices>()
            .heard(),
        0
    );
}

#[test]
fn a_towns_firework_show_is_heard_while_it_burns_and_one_far_off_is_not() {
    let mut app = app();
    app.world.spawn((
        AudioListener::default(),
        Transform::from_xyz(0.0, 60.0, 150.0),
    ));
    app.update();
    let show = app
        .world
        .spawn((Name::new("fireworks"), Transform::from_xyz(0.0, 2.0, 0.0)))
        .id();
    app.world.spawn((
        Name::new("fireworks"),
        Transform::from_xyz(5_000.0, 2.0, 0.0),
    ));
    let mut cues = Vec::new();
    for _ in 0..3 {
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("fireworks"))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(cues, vec!["fireworks.show".to_string()]);
    assert_eq!(
        app.world
            .resource::<engine_audio::fireworks::Shows>()
            .heard(),
        1
    );
    app.world.despawn(show);
    app.update();
    assert_eq!(
        app.world
            .resource::<engine_audio::fireworks::Shows>()
            .heard(),
        0
    );
}

#[test]
fn the_sky_carriers_escort_biplanes_are_heard_as_aircraft() {
    let mut app = app();
    let wing = app
        .world
        .spawn((
            Name::new("Escort fighter"),
            Transform::from_xyz(0.0, 200.0, 0.0),
        ))
        .id();
    let other = app
        .world
        .spawn((Name::new("Trade line: Fish"), Transform::default()))
        .id();
    app.update();
    app.update();
    assert_eq!(
        app.world.get::<engine_audio::Traffic>(wing).copied(),
        Some(engine_audio::Traffic::Prop {
            engines: 1,
            span_m: 9.0
        })
    );
    assert!(app.world.get::<engine_audio::Traffic>(other).is_none());
}

#[test]
fn a_knock_and_a_key_at_a_door_are_heard_but_not_from_down_the_street() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(2.0, 0.0, -3.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -80.0)).id();
    let heard = |app: &mut App| {
        let mut n = Vec::new();
        for _ in 0..2 {
            app.update();
            n.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("door."))
                    .map(|c| c.name.clone()),
            );
        }
        n
    };
    for (who, name) in [
        (near, "knock_door"),
        (far, "knock_door"),
        (near, "open_door"),
    ] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    assert_eq!(heard(&mut app), vec!["door.knock".to_string()]);
    app.world.write_message(AnimationTrigger {
        entity: near,
        name: "unlock_door".into(),
    });
    assert_eq!(heard(&mut app), vec!["door.unlock".to_string()]);
}

#[test]
fn a_smoke_canister_is_heard_while_it_burns_and_a_chimney_is_not_one() {
    use engine_world::SmokeEmission;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update();
    let gas = |radius: f32, temperature_c: f32| SmokeEmission {
        position: DVec3::new(2.0, 0.2, -6.0),
        velocity: Vec3::Y * 0.6,
        radius,
        mass_kg: 0.001,
        temperature_c,
        darkness: 0.25,
    };
    let mut cues = Vec::new();
    for _ in 0..10 {
        app.world.write_message(gas(0.6, 60.0));
        app.world.write_message(gas(0.15, 60.0));
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("smoke"))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(cues, vec!["smoke.canister".to_string()]);
    assert_eq!(
        app.world
            .resource::<engine_audio::canisters::Canisters>()
            .heard(),
        1
    );
    for _ in 0..20 {
        app.update();
    }
    assert_eq!(
        app.world
            .resource::<engine_audio::canisters::Canisters>()
            .heard(),
        0
    );
}

#[test]
fn a_horse_standing_fidgets_and_one_walking_on_does_not() {
    use engine_world::animation::{AnimationParams, BodyRequest};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let standing = app
        .world
        .spawn((
            Transform::from_xyz(2.0, 0.0, -3.0),
            BodyRequest::new("cob"),
            AnimationParams::default(),
        ))
        .id();
    let walking = app
        .world
        .spawn((
            Transform::from_xyz(-2.0, 0.0, -3.0),
            BodyRequest::new("horse"),
            AnimationParams::default(),
        ))
        .id();
    let mut from = Vec::new();
    for _ in 0..(20 * 30) {
        app.world
            .get_mut::<Transform>(walking)
            .unwrap()
            .translation
            .x -= 1.5 / 30.0;
        app.update();
        from.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("stalled"))
                .filter_map(|c| c.position),
        );
    }
    let at = app.world.get::<Transform>(standing).unwrap().translation;
    assert!(from.len() >= 2, "{}", from.len());
    assert!(from.iter().all(|p| p.distance(at) < 2.0), "{from:?}");
}

#[test]
fn still_shallow_water_bubbles_and_fish_rise_but_not_a_river() {
    use engine_world::{WaterQuery, WaterSample};
    struct Still(f32);
    impl WaterQuery for Still {
        fn sample(&self, _: DVec3) -> Option<WaterSample> {
            Some(WaterSample {
                surface_height: 0.0,
                depth: 1.0,
                velocity: Vec3::new(self.0, 0.0, 0.0),
                normal: Vec3::Y,
            })
        }
    }
    let heard = |flow: f32| {
        let mut app = app();
        app.insert_resource(engine_world::Water(std::sync::Arc::new(Still(flow))));
        app.world
            .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
        let mut n = 0;
        for _ in 0..(60 * 30) {
            app.update();
            n += app
                .world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("pond."))
                .count();
        }
        n
    };
    assert!(heard(0.0) >= 10, "{}", heard(0.0));
    assert_eq!(heard(1.2), 0);
}

#[test]
fn rats_feeding_gnaw_and_squabble_and_one_bolts_with_a_squeak() {
    use engine_world::animation::{AnimationParams, BodyRequest};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut feeding = AnimationParams::default();
    feeding.set("graze", 1.0);
    for x in [-0.3, 0.3] {
        app.world.spawn((
            Transform::from_xyz(x, 0.0, -2.5),
            BodyRequest::new("rat"),
            feeding.clone(),
        ));
    }
    let bolter = app
        .world
        .spawn((
            Transform::from_xyz(4.0, 0.0, 3.0),
            BodyRequest::new("brown_rat"),
            AnimationParams::default(),
        ))
        .id();
    // A rabbit feeding is not a rat.
    app.world.spawn((
        Transform::from_xyz(0.0, 0.0, 2.0),
        BodyRequest::new("rabbit"),
        feeding.clone(),
    ));
    let mut names: Vec<String> = Vec::new();
    for i in 0..(30 * 30) {
        if (300..330).contains(&i) {
            app.world
                .get_mut::<Transform>(bolter)
                .unwrap()
                .translation
                .x += 2.2 / 30.0;
        }
        app.update();
        names.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("rat."))
                .map(|c| c.name.clone()),
        );
    }
    let count = |n: &str| names.iter().filter(|c| *c == n).count();
    assert!(count("rat.gnaw") >= 3, "{names:?}");
    assert!(count("rat.squabble") >= 1, "{names:?}");
    assert_eq!(count("rat.bolt"), 1, "{names:?}");
}

#[test]
fn wrists_tied_behind_the_back_are_heard_from_the_captor_only() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let body = app.world.spawn(Transform::from_xyz(0.5, 0.0, -2.5)).id();
    let captor = app.world.spawn(Transform::from_xyz(1.0, 0.0, -2.4)).id();
    for (who, name) in [(captor, "tie_wrists"), (body, "wrists_tied")] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    let mut heard = Vec::new();
    for _ in 0..3 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("rescue"))
                .map(|c| (c.name.clone(), c.position)),
        );
    }
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!(heard[0].0, "rescue.tie_wrists");
    let at = heard[0].1.unwrap();
    assert!((at.x - 1.0).abs() < 0.1, "{at:?}");
}

#[test]
fn a_runner_ducking_sticking_a_landing_and_stepping_off_a_rope_is_heard() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let runner = app.world.spawn(Transform::from_xyz(0.0, 0.0, -4.0)).id();
    let mut heard = Vec::new();
    for name in ["duck", "land_stick", "step_off"] {
        app.world.write_message(AnimationTrigger {
            entity: runner,
            name: name.into(),
        });
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("move."))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(heard, vec!["move.duck", "move.stick", "move.land"]);
}

#[test]
fn a_guard_searching_is_heard_listening_close_and_prodding_far() {
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app.world.spawn(Transform::from_xyz(1.0, 0.0, -4.0)).id();
    let far = app.world.spawn(Transform::from_xyz(0.0, 0.0, -15.0)).id();
    let mut heard = Vec::new();
    for (who, name) in [
        (near, "listen_torch"),
        (far, "listen"),
        (far, "prod"),
        (near, "check_under"),
        (near, "give_up_search"),
    ] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("search."))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(
        heard,
        vec![
            "search.listen",
            "search.prod",
            "search.check_under",
            "search.give_up"
        ]
    );
}

#[test]
fn a_captive_hauled_up_and_marched_off_and_one_cut_free_are_heard_but_not_far_off() {
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let spawn = |app: &mut App, x: f64, z: f64| {
        app.world
            .spawn((AnimationParams::default(), Transform::from_xyz(x, 0.0, z)))
            .id()
    };
    let captor = spawn(&mut app, -2.0, -2.0);
    let thief = spawn(&mut app, -2.4, -1.6);
    let friend = spawn(&mut app, 2.0, -1.4);
    let woman = spawn(&mut app, 2.1, -1.0);
    // Out of earshot: another escort a long way off.
    let far = spawn(&mut app, 0.0, -60.0);
    app.world
        .get_mut::<AnimationParams>(far)
        .unwrap()
        .set("escorting", 1.0);
    for (who, name) in [
        (captor, "haul_up"),
        (thief, "hauled_up"),
        (friend, "cut_rope"),
        (woman, "cut_free"),
        (far, "haul_up"),
    ] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: name.into(),
        });
    }
    app.world
        .get_mut::<AnimationParams>(captor)
        .unwrap()
        .set("escorting", 1.0);
    let mut heard = Vec::new();
    // Up, then marched for a while (30 fps).
    for _ in 0..(12 * 30) {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("captive"))
                .map(|c| (c.name.clone(), c.position.unwrap())),
        );
    }
    let names: Vec<&str> = heard.iter().map(|h| h.0.as_str()).collect();
    for want in [
        "captive.haul_up",
        "captive.hauled_up",
        "captive.cut_rope",
        "captive.cut_free",
    ] {
        assert_eq!(names.iter().filter(|n| **n == want).count(), 1, "{names:?}");
    }
    let marched = heard.iter().filter(|h| h.0 == "captive.marched").count();
    assert!((2..=4).contains(&marched), "{names:?}");
    assert!(heard.iter().all(|h| h.1.z > -10.0), "{heard:?}");
}

#[test]
fn hiding_in_a_chest_muffles_the_world_until_the_hero_climbs_out_and_a_guard_close_is_heard_in_the_heart()
 {
    use engine_audio::hiding::Hiding;
    use engine_world::animation::AnimationParams;
    use engine_world::{Interactor, StoryEvent};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.6, 1.2)));
    let chest = app.world.spawn(Transform::from_xyz(0.0, 0.0, 0.0)).id();
    let hero = app
        .world
        .spawn((
            Interactor,
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.1, 0.0),
        ))
        .id();
    let guard = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-20.0, 0.0, 0.0),
        ))
        .id();
    let say = |app: &mut App, kind: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(hero),
            target: Some(chest),
            item: "chest".into(),
            ..Default::default()
        });
    };
    let mut heard: Vec<String> = Vec::new();
    let run = |app: &mut App, frames: usize, heard: &mut Vec<String>| {
        for _ in 0..frames {
            app.update();
            heard.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("hide"))
                    .map(|c| c.name.clone()),
            );
        }
    };
    assert_eq!(app.world.resource::<Hiding>().muffle(), 0.0);
    say(&mut app, "hid");
    run(&mut app, 6 * 30, &mut heard);
    assert!(app.world.resource::<Hiding>().muffle() > 0.4);
    assert_eq!(heard[0], "hide.settle_box", "{heard:?}");
    assert!(heard.iter().any(|h| h == "hide.breath"), "{heard:?}");
    assert!(!heard.iter().any(|h| h == "hide.heart"), "{heard:?}");
    // A guard right by the chest: the breath held, the heart heard.
    app.world.get_mut::<Transform>(guard).unwrap().translation = DVec3::new(1.5, 0.0, 1.0);
    heard.clear();
    run(&mut app, 5 * 30, &mut heard);
    assert!(
        heard.iter().filter(|h| *h == "hide.heart").count() >= 5,
        "{heard:?}"
    );
    assert!(!heard.iter().any(|h| h == "hide.breath"), "{heard:?}");
    // Out over the rim.
    app.world.get_mut::<Transform>(hero).unwrap().translation = DVec3::new(0.7, 0.0, 0.8);
    say(&mut app, "came_out");
    heard.clear();
    run(&mut app, 30, &mut heard);
    assert_eq!(app.world.resource::<Hiding>().muffle(), 0.0);
    assert_eq!(heard, vec!["hide.out_of_box"]);
}

#[test]
fn the_barrows_dead_are_heard_rising_from_their_bones() {
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update();
    for (n, x) in [(1, -2.15), (2, 2.15)] {
        app.world.spawn((
            Name::new(format!("Barrow soldier {n}")),
            Transform::from_xyz(x, 0.95, -3.0),
        ));
    }
    // Not one of them.
    app.world.spawn((
        Name::new("Barrow back door"),
        Transform::from_xyz(0.0, 1.0, -8.0),
    ));
    let mut heard = Vec::new();
    for _ in 0..3 {
        app.update();
        heard.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("minion"))
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(heard, vec!["minion.barrow_dead.rise"; 2]);
}

#[test]
fn an_arrow_into_a_straw_butt_is_heard_in_the_straw_and_a_miss_beside_it_in_the_earth() {
    use engine_world::{ItemClass, Loadout, ProjectileTrace, StoryEvent};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let archer = app
        .world
        .spawn((
            Loadout {
                main: ItemClass::Bow,
                ..Default::default()
            },
            Transform::from_xyz(0.5, 0.0, 0.0),
        ))
        .id();
    let butt = app.world.spawn(Transform::from_xyz(0.0, 0.0, -15.0)).id();
    app.update();
    let shot = |app: &mut App, to: DVec3, struck: bool| -> Vec<String> {
        app.world.write_message(ProjectileTrace {
            from: DVec3::new(0.5, 1.5, 0.0),
            to,
            radius: 0.05,
            speed: 55.0,
            shooter: Some(archer),
        });
        if struck {
            app.world.write_message(StoryEvent {
                kind: "butt_struck".into(),
                actor: Some(archer),
                target: Some(butt),
                item: "arrow".into(),
                ..Default::default()
            });
        }
        let mut h = Vec::new();
        for _ in 0..20 {
            app.update();
            h.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name == "shot.butt" || c.name == "shot.lands")
                    .map(|c| c.name.clone()),
            );
        }
        h
    };
    assert_eq!(
        shot(&mut app, DVec3::new(0.1, 1.2, -14.8), true),
        vec!["shot.butt"]
    );
    // Wide, into the earth 6 m off it.
    assert_eq!(
        shot(&mut app, DVec3::new(6.0, 0.0, -16.0), false),
        vec!["shot.lands"]
    );
}

#[test]
fn a_great_spells_tell_is_heard_growing_and_stops_when_its_marks_are_gone() {
    use engine_audio::spell_tells::Tells;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    app.update();
    let at = Vec3::new(-3.0, 0.05, -6.0);
    let parts: Vec<Entity> = [0.03, 1.0, 3.0, 3.0]
        .into_iter()
        .map(|s| {
            let mut t = Transform::from_xyz(at.x.into(), at.y.into(), at.z.into());
            t.scale = Vec3::new(s, 1.0, s);
            app.world.spawn((Name::new("Spell tell"), t)).id()
        })
        .collect();
    let mut first = Vec::new();
    for k in 1..=30 {
        app.world.get_mut::<Transform>(parts[0]).unwrap().scale =
            Vec3::new(k as f32 / 40.0, 1.0, k as f32 / 40.0);
        app.update();
        first.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name == "spell.tell")
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(first.len(), 1, "one tell, one voice: {first:?}");
    let heard = app.world.resource::<Tells>().heard();
    assert_eq!(heard.len(), 1);
    assert!((heard[0] - 0.75).abs() < 0.02, "{heard:?}");
    // Left: the count meets the edge.
    app.world.get_mut::<Transform>(parts[0]).unwrap().scale = Vec3::new(1.05, 1.0, 1.05);
    app.update();
    assert!(app.world.resource::<Tells>().heard().is_empty());
    for e in parts {
        app.world.despawn(e);
    }
    app.update();
    assert!(app.world.resource::<Tells>().heard().is_empty());
}

#[test]
fn a_faint_and_a_sleepers_drop_are_heard_and_a_knockout_and_a_slumped_sleeper_are_not() {
    use engine_audio::collapse::{Collapse, Collapses};
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    use engine_world::{Appearance, StoryEvent};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let person = |app: &mut App, x: f64| {
        app.world
            .spawn((
                Appearance::default(),
                AnimationParams::default(),
                Transform::from_xyz(x, 0.0, -4.0),
            ))
            .id()
    };
    let fainting = person(&mut app, 2.0);
    let sleeping = person(&mut app, -2.0);
    let knocked = person(&mut app, 0.0);
    let draught = person(&mut app, 1.0);
    let far = person(&mut app, 0.0);
    app.world.get_mut::<Transform>(far).unwrap().translation.z = -60.0;
    app.update();
    let set = |app: &mut App, e: Entity, name: &str, v: f32| {
        app.world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set(name, v);
    };
    // All go down at once: the knocked-out one by a punch, the slumped one from a draught.
    set(&mut app, knocked, "knocked_out", 1.0);
    for e in [fainting, sleeping, knocked, draught, far] {
        set(&mut app, e, "downed", 1.0);
    }
    for (e, kind) in [(fainting, "fainted"), (draught, "fell_asleep")] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(e),
            ..Default::default()
        });
    }
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(
        app.world.resource::<Collapses>().heard(),
        &[
            Collapse::Down { faint: true },
            Collapse::Down { faint: false }
        ]
    );
    // Both up again: the sleeper's get-up is heard; the fainted one's comes by its trigger
    // (`feints.rs`), so it is not heard twice.
    set(&mut app, sleeping, "downed", 0.0);
    set(&mut app, fainting, "downed", 0.0);
    app.world.write_message(AnimationTrigger {
        entity: fainting,
        name: "get_up_back".into(),
    });
    for _ in 0..30 {
        app.update();
    }
    assert_eq!(
        app.world.resource::<Collapses>().heard().last(),
        Some(&Collapse::Up)
    );
    assert_eq!(app.world.resource::<Collapses>().heard().len(), 3);
}

#[test]
fn the_badly_hurt_sink_breathe_hard_and_get_up_and_one_helped_up_is_left_to_the_helper() {
    use engine_audio::wounded::{Wounded, Woundings};
    use engine_world::Appearance;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let person = |app: &mut App, x: f64| {
        app.world
            .spawn((
                Appearance::default(),
                AnimationParams::default(),
                Transform::from_xyz(x, 0.0, -3.0),
            ))
            .id()
    };
    let alone = person(&mut app, 1.0);
    let helped = person(&mut app, -1.0);
    app.update();
    let set = |app: &mut App, e: Entity, v: f32| {
        app.world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set("slumped", v);
    };
    set(&mut app, alone, 1.0);
    set(&mut app, helped, 1.0);
    // Sat there six seconds: two sinkings, then breathing hard.
    for _ in 0..(6 * 30) {
        app.update();
    }
    let heard = app.world.resource::<Woundings>().heard().to_vec();
    assert_eq!(&heard[..2], &[Wounded::Down, Wounded::Down]);
    assert!(
        heard[2..].iter().all(|w| *w == Wounded::Breath) && heard.len() >= 4,
        "{heard:?}"
    );
    // Both up: one alone, one helped up by a neighbour.
    set(&mut app, alone, 0.0);
    set(&mut app, helped, 0.0);
    app.world.write_message(AnimationTrigger {
        entity: helped,
        name: "help_up".into(),
    });
    let n = heard.len();
    for _ in 0..(3 * 30) {
        app.update();
    }
    assert_eq!(
        &app.world.resource::<Woundings>().heard()[n..],
        &[Wounded::Up]
    );
}

#[test]
fn one_walking_hunched_over_a_wound_gasps_until_he_straightens() {
    use engine_audio::wounded::{Wounded, Woundings};
    use engine_world::Appearance;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let him = app
        .world
        .spawn((
            Appearance::default(),
            AnimationParams::default(),
            Transform::from_xyz(1.0, 0.0, -3.0),
        ))
        .id();
    app.update();
    let set = |app: &mut App, v: f32| {
        app.world
            .get_mut::<AnimationParams>(him)
            .unwrap()
            .set("clutch", v);
    };
    set(&mut app, 1.0);
    // Four seconds hunched: a ragged breath at 0.4, 1.9 and 3.4 s.
    for _ in 0..(4 * 30) {
        app.update();
    }
    assert_eq!(
        app.world.resource::<Woundings>().heard(),
        &[Wounded::Gasp; 3]
    );
    set(&mut app, 0.0);
    for _ in 0..(4 * 30) {
        app.update();
    }
    assert_eq!(app.world.resource::<Woundings>().heard().len(), 3);
}

#[test]
fn a_nod_close_by_and_folded_arms_are_heard_and_a_nod_across_the_square_is_not() {
    use engine_audio::gestures::{Gesture, Gestures};
    use engine_world::Appearance;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let person = |app: &mut App, z: f64| {
        app.world
            .spawn((
                Appearance::default(),
                AnimationParams::default(),
                Transform::from_xyz(0.0, 0.0, z),
            ))
            .id()
    };
    let near = person(&mut app, -2.0);
    let far = person(&mut app, -30.0);
    app.update();
    for e in [near, far] {
        app.world.write_message(AnimationTrigger {
            entity: e,
            name: "nod_yes".into(),
        });
    }
    app.update();
    let fold = |app: &mut App, v: f32| {
        app.world
            .get_mut::<AnimationParams>(near)
            .unwrap()
            .set("cross_arms", v);
        for _ in 0..10 {
            app.update();
        }
    };
    fold(&mut app, 1.0);
    fold(&mut app, 0.0);
    assert_eq!(
        app.world.resource::<Gestures>().heard(),
        &[Gesture::Nod, Gesture::ArmsFolded, Gesture::LetGo]
    );
}

#[test]
fn a_purse_handed_over_at_knifepoint_is_the_victims_not_you_coming_round_robbed() {
    use engine_audio::knifepoint::{Knifepoint, Knifepoints};
    use engine_world::StoryEvent;
    let mut app = app();
    let you = app
        .world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)))
        .id();
    let him = app.world.spawn(Transform::from_xyz(0.0, 0.0, -1.2)).id();
    app.update();
    for (kind, item, amount) in [("threatened", "cowed", 0.0), ("robbed", "purse", 14.0)] {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(you),
            target: Some(him),
            item: item.into(),
            amount,
            ..Default::default()
        });
    }
    let mut names = Vec::new();
    for _ in 0..30 {
        app.update();
        names.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .map(|c| c.name.clone()),
        );
    }
    assert_eq!(
        app.world.resource::<Knifepoints>().heard(),
        &[Knifepoint::Cowed, Knifepoint::Purse(14)]
    );
    assert!(!names.iter().any(|n| n.starts_with("daze")), "{names:?}");
}

#[test]
fn one_cowering_shakes_until_up_and_one_standing_scared_is_not_heard_panting() {
    use engine_audio::cowering::{Fear, Fears};
    use engine_world::Appearance;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let person = |app: &mut App, x: f64| {
        app.world
            .spawn((
                Appearance::default(),
                AnimationParams::default(),
                Transform::from_xyz(x, 0.0, -3.0),
            ))
            .id()
    };
    let down = person(&mut app, 1.0);
    let still = person(&mut app, -1.0);
    app.update();
    app.world
        .get_mut::<AnimationParams>(down)
        .unwrap()
        .set("cower", 1.0);
    // Afraid but standing still: no running breaths.
    app.world
        .get_mut::<AnimationParams>(still)
        .unwrap()
        .set("afraid", 1.0);
    // Two seconds down: the duck at once, a shaking breath at 0.9 s and 1.7 s.
    for _ in 0..(2 * 30) {
        app.update();
    }
    app.world
        .get_mut::<AnimationParams>(down)
        .unwrap()
        .set("cower", 0.0);
    app.update();
    let heard = app.world.resource::<Fears>().heard().to_vec();
    assert_eq!(heard.first(), Some(&Fear::Down), "{heard:?}");
    assert_eq!(heard.last(), Some(&Fear::Up), "{heard:?}");
    assert_eq!(heard.len(), 4, "{heard:?}");
    assert!(
        heard[1..3]
            .iter()
            .all(|f| matches!(f, Fear::Shaking { .. })),
        "{heard:?}"
    );
}

#[test]
fn the_seeker_counts_aloud_and_stops_when_the_counting_stops() {
    use engine_audio::counting::Counts;
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -4.0),
        ))
        .id();
    let far = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -60.0),
        ))
        .id();
    app.update();
    for e in [near, far] {
        app.world
            .get_mut::<AnimationParams>(e)
            .unwrap()
            .set("count", 1.0);
    }
    app.update();
    assert_eq!(app.world.resource::<Counts>().heard(), 1);
    let counting = || {
        let msgs = app.world.resource::<Messages<AudioCue>>();
        msgs.iter_current_update_messages()
            .find(|c| c.name == "play.counting")
            .map(|c| c.voice)
    };
    let voice = counting().expect("a counting cue");
    for _ in 0..30 {
        app.update();
    }
    assert!(app.world.resource::<Audio>().is_playing(voice));
    // Called off after a second: the voice stops.
    app.world
        .get_mut::<AnimationParams>(near)
        .unwrap()
        .set("count", 0.0);
    for _ in 0..15 {
        app.update();
    }
    assert!(!app.world.resource::<Audio>().is_playing(voice));
}

#[test]
fn one_getting_out_through_smoke_coughs_into_the_sleeve_and_breathes_through_it() {
    use engine_audio::smoky::{Smokes, Smoky};
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let her = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-4.0, 0.0, -3.0),
        ))
        .id();
    app.update();
    app.world
        .get_mut::<AnimationParams>(her)
        .unwrap()
        .set("smoke", 1.0);
    app.world.write_message(AnimationTrigger {
        entity: her,
        name: "cough".into(),
    });
    // Four seconds walking out at 2 m/s: the fit, then breaths through the sleeve after it.
    for i in 0..(4 * 30) {
        app.world.get_mut::<Transform>(her).unwrap().translation.x = -4.0 + i as f64 / 15.0;
        app.update();
    }
    let heard = app.world.resource::<Smokes>().heard().to_vec();
    assert_eq!(heard[0], Smoky::Fit { sleeve: true });
    assert!(heard.len() >= 2, "{heard:?}");
    assert!(heard[1..].iter().all(|s| *s == Smoky::Sleeve), "{heard:?}");
}

#[test]
fn a_toast_across_a_table_is_one_clink_for_the_pair_and_a_spoonful_is_heard() {
    use engine_audio::dining::{Dining, Dinings};
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.2, 0.0)));
    let at = |app: &mut App, z: f64| app.world.spawn(Transform::from_xyz(0.0, 0.0, z)).id();
    let (a, b) = (at(&mut app, -1.3), at(&mut app, -2.3));
    app.update();
    for (e, name) in [(a, "toast_seated"), (b, "toast_seated")] {
        app.world.write_message(AnimationTrigger {
            entity: e,
            name: name.into(),
        });
    }
    app.update();
    app.world.write_message(AnimationTrigger {
        entity: a,
        name: "eat".into(),
    });
    app.update();
    assert_eq!(
        app.world.resource::<Dinings>().heard(),
        &[Dining::Toast { pair: true }, Dining::Eat]
    );
}

#[test]
fn one_kneeling_at_a_shrine_is_heard_going_down_whispering_and_getting_up() {
    use engine_audio::prayer::{Prayer, Prayers};
    use engine_world::animation::AnimationParams;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let near = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -2.5),
        ))
        .id();
    let far = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -40.0),
        ))
        .id();
    app.update();
    let set = |app: &mut App, v: f32| {
        for e in [near, far] {
            app.world
                .get_mut::<AnimationParams>(e)
                .unwrap()
                .set("pray", v);
        }
    };
    set(&mut app, 1.0);
    // Down, then 3 s at prayer: the first line whispered.
    for _ in 0..90 {
        app.update();
    }
    assert_eq!(
        app.world.resource::<Prayers>().heard(),
        &[Prayer::Down, Prayer::Line]
    );
    set(&mut app, 0.0);
    app.update();
    assert_eq!(
        app.world.resource::<Prayers>().heard(),
        &[Prayer::Down, Prayer::Line, Prayer::Up]
    );
}

#[test]
fn a_lift_felt_is_a_hand_at_the_belt_and_the_hurt_tended_flat_are_heard() {
    use engine_world::StoryEvent;
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mark = app.world.spawn(Transform::from_xyz(1.0, 0.0, -2.0)).id();
    let giver = app.world.spawn(Transform::from_xyz(-1.0, 0.0, -2.0)).id();
    let hurt = app.world.spawn(Transform::from_xyz(0.0, 0.0, -3.0)).id();
    app.update();
    // The mark feels the lift; the giver at the hat finds its purse gone (heard as that).
    for who in [mark, giver] {
        app.world.write_message(AnimationTrigger {
            entity: who,
            name: "pat_purse".into(),
        });
    }
    app.world.write_message(StoryEvent {
        kind: "purse_gone".into(),
        actor: Some(giver),
        ..Default::default()
    });
    // Water given to one lying where it fell.
    app.world.write_message(AnimationTrigger {
        entity: hurt,
        name: "drink_given_downed".into(),
    });
    let mut cues = Vec::new();
    for _ in 0..20 {
        app.update();
        cues.extend(
            app.world
                .resource::<Messages<AudioCue>>()
                .iter_current_update_messages()
                .filter(|c| c.name.starts_with("cutpurse.") || c.name.starts_with("rescue."))
                .map(|c| c.name.clone()),
        );
    }
    cues.sort();
    assert_eq!(
        cues,
        ["cutpurse.felt", "cutpurse.gone", "rescue.drink_given"]
    );
}

#[test]
fn a_crafts_goes_out_and_in_are_heard_by_npc_ais_names_and_not_as_battening() {
    use engine_world::StoryEvent;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let potter = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(2.0, 0.0, -3.0),
        ))
        .id();
    app.update();
    let story = |app: &mut App, kind: &str| {
        app.world.write_message(StoryEvent {
            kind: kind.into(),
            actor: Some(potter),
            item: "potter".into(),
            ..Default::default()
        });
    };
    let trigger = |app: &mut App, name: &str| {
        app.world.write_message(AnimationTrigger {
            entity: potter,
            name: name.into(),
        });
    };
    let heard = |app: &mut App| -> Vec<String> {
        let mut out = Vec::new();
        for _ in 0..3 {
            app.update();
            out.extend(
                app.world
                    .resource::<Messages<AudioCue>>()
                    .iter_current_update_messages()
                    .filter(|c| c.name.starts_with("trade.") || c.name.starts_with("batten"))
                    .map(|c| c.name.clone()),
            );
        }
        out
    };
    // The first day: its goes out unheard (nothing yet names the craft), the last set down.
    trigger(&mut app, "set_out");
    assert!(heard(&mut app).is_empty());
    story(&mut app, "craft_out");
    assert_eq!(heard(&mut app), ["trade.carry.potter"]);
    trigger(&mut app, "set_aside_left");
    assert_eq!(heard(&mut app), ["trade.set_aside.potter"]);
    // A storm brews and it carries its work in: its work's, not a woodpile sheeted.
    app.world.write_message(StoryEvent {
        kind: "storm_coming".into(),
        amount: 3.0,
        ..Default::default()
    });
    trigger(&mut app, "pack_in");
    assert_eq!(heard(&mut app), ["trade.carry.potter"]);
    story(&mut app, "craft_in");
    heard(&mut app);
    // Another day: each go out heard, and the craft_out after them not again.
    for _ in 0..100 {
        app.update();
    }
    trigger(&mut app, "set_out");
    assert_eq!(heard(&mut app), ["trade.carry.potter"]);
    story(&mut app, "craft_out");
    assert!(heard(&mut app).is_empty());
}

#[test]
fn fidgets_by_the_count_and_by_trigger_are_heard_but_not_the_yawn() {
    use engine_audio::gestures::{FIDGET_COUNT, FIDGET_LAST, Gesture, Gestures};
    use engine_world::Appearance;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let her = app
        .world
        .spawn((
            Appearance::default(),
            AnimationParams::default(),
            Transform::from_xyz(0.0, 0.0, -2.0),
        ))
        .id();
    app.update();
    // Animation's idles count each fidget and name the last: rub hands, then a yawn.
    for (n, which) in [(1.0, 2.0), (2.0, 5.0)] {
        let mut p = app.world.get_mut::<AnimationParams>(her).unwrap();
        p.set(FIDGET_LAST, which);
        p.set(FIDGET_COUNT, n);
        for _ in 0..5 {
            app.update();
        }
    }
    app.world.write_message(AnimationTrigger {
        entity: her,
        name: "brush_sleeve".into(),
    });
    app.update();
    assert_eq!(
        app.world.resource::<Gestures>().heard(),
        &[Gesture::RubHands, Gesture::BrushSleeve]
    );
}

#[test]
fn sitting_down_by_a_fire_poking_it_and_getting_up_are_heard_close_by_only() {
    use engine_audio::camp::{Camp, Camps};
    use engine_world::Appearance;
    use engine_world::animation::{AnimationParams, AnimationTrigger};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.0, 0.0)));
    let person = |app: &mut App, z: f64| {
        app.world
            .spawn((
                Appearance::default(),
                AnimationParams::default(),
                Transform::from_xyz(0.0, 0.0, z),
            ))
            .id()
    };
    let near = person(&mut app, -1.5);
    let far = person(&mut app, -40.0);
    app.update();
    let sit = |app: &mut App, v: f32| {
        for e in [near, far] {
            app.world
                .get_mut::<AnimationParams>(e)
                .unwrap()
                .set("sit_ground", v);
        }
        for _ in 0..5 {
            app.update();
        }
    };
    sit(&mut app, 1.0);
    for e in [near, far] {
        app.world.write_message(AnimationTrigger {
            entity: e,
            name: "poke_fire".into(),
        });
    }
    app.update();
    sit(&mut app, 0.0);
    assert_eq!(
        app.world.resource::<Camps>().heard(),
        &[Camp::SitDown, Camp::PokeFire, Camp::GetUp]
    );
}

#[test]
fn a_handshake_is_heard_once_for_the_pair_and_one_across_the_square_is_not() {
    use engine_audio::greet::{Greeting, Greetings};
    use engine_world::animation::AnimationTrigger;
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let at = |app: &mut App, x: f64, z: f64| app.world.spawn(Transform::from_xyz(x, 0.0, z)).id();
    let near = [at(&mut app, 0.0, -3.0), at(&mut app, 0.0, -3.95)];
    let far = [at(&mut app, 0.0, -40.0), at(&mut app, 0.0, -40.36)];
    app.update();
    for (pair, name) in [(near, "shake_hands"), (far, "embrace")] {
        for e in pair {
            app.world.write_message(AnimationTrigger {
                entity: e,
                name: name.into(),
            });
        }
    }
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(
        app.world.resource::<Greetings>().heard(),
        &[Greeting::Handshake]
    );
}

#[test]
fn a_hamstrung_fighter_drops_to_the_knee_and_drags_on_and_a_limp_body_does_not() {
    use engine_audio::hobbled::{Hobbled, Hobblings};
    use engine_world::animation::Ragdoll;
    use engine_world::combat::{BodyInjuries, BodyZone};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let fighter = app
        .world
        .spawn((BodyInjuries::default(), Transform::from_xyz(1.0, 0.0, -4.0)))
        .id();
    let dead = app
        .world
        .spawn((
            BodyInjuries::default(),
            Ragdoll { weight: 1.0 },
            Transform::from_xyz(-1.0, 0.0, -4.0),
        ))
        .id();
    app.update();
    for e in [fighter, dead] {
        app.world
            .get_mut::<BodyInjuries>(e)
            .unwrap()
            .get_mut(BodyZone::KneeR)
            .wound = 0.8;
    }
    // Then two seconds dragging 1.2 m.
    app.update();
    for _ in 0..60 {
        app.world
            .get_mut::<Transform>(fighter)
            .unwrap()
            .translation
            .x -= 0.02;
        app.update();
    }
    let heard = app.world.resource::<Hobblings>().heard();
    assert_eq!(heard[0], Hobbled::GivesOut);
    let hitches = heard[1..]
        .iter()
        .filter(|h| matches!(h, Hobbled::Hitch { .. }))
        .count();
    assert_eq!(hitches, 3, "{heard:?}");
    assert_eq!(heard.len(), 4);
}

#[test]
fn a_sword_falls_from_a_cut_arm_and_one_sheathed_does_not() {
    use engine_audio::disarmed::{Drops, Fell};
    use engine_world::combat::{BodyInjuries, BodyZone, ItemClass, Loadout};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let armed = |app: &mut App, x: f64| {
        app.world
            .spawn((
                BodyInjuries::default(),
                Loadout {
                    main: ItemClass::OneHandedBlade,
                    off: ItemClass::None,
                    two_handed: false,
                },
                Transform::from_xyz(x, 0.0, -4.0),
            ))
            .id()
    };
    let cut = armed(&mut app, 1.0);
    let sheathing = armed(&mut app, -1.0);
    app.update();
    app.world
        .get_mut::<BodyInjuries>(cut)
        .unwrap()
        .get_mut(BodyZone::HandR)
        .wound = 0.7;
    for e in [cut, sheathing] {
        app.world.get_mut::<Loadout>(e).unwrap().main = ItemClass::None;
    }
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        app.world.resource::<Drops>().heard(),
        &[Fell::Steel { heavy: false }]
    );
}

#[test]
fn a_bleeding_body_drips_close_by_until_it_clots_and_one_far_off_is_not_heard() {
    use engine_audio::bleeding::Bleedings;
    use engine_world::combat::{BodyInjuries, BodyZone};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let body = |app: &mut App, z: f64| {
        app.world
            .spawn((BodyInjuries::default(), Transform::from_xyz(0.5, 0.0, z)))
            .id()
    };
    let near = body(&mut app, -1.5);
    let far = body(&mut app, -30.0);
    app.update();
    for e in [near, far] {
        app.world
            .get_mut::<BodyInjuries>(e)
            .unwrap()
            .get_mut(BodyZone::ThighR)
            .bleeding = 0.8;
    }
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(app.world.resource::<Bleedings>().heard(), 1);
    // Clotted.
    app.world
        .get_mut::<BodyInjuries>(near)
        .unwrap()
        .get_mut(BodyZone::ThighR)
        .bleeding = 0.0;
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(app.world.resource::<Bleedings>().heard(), 0);
}

#[test]
fn only_the_bad_legs_steps_scuff() {
    use engine_audio::limping::Limps;
    use engine_world::animation::{AnimationEvent, AnimationParams};
    let mut app = app();
    app.world
        .spawn((AudioListener::default(), Transform::from_xyz(0.0, 1.7, 0.0)));
    let mut lame = AnimationParams::default();
    lame.set("lame_r", 1.0);
    let limper = app
        .world
        .spawn((lame, Transform::from_xyz(1.0, 0.0, -2.0)))
        .id();
    let walker = app
        .world
        .spawn((
            AnimationParams::default(),
            Transform::from_xyz(-1.0, 0.0, -2.0),
        ))
        .id();
    app.update();
    for k in 0..6 {
        for who in [limper, walker] {
            app.world.write_message(AnimationEvent {
                entity: who,
                name: "footstep".into(),
                bone: Some(if k % 2 == 0 { "foot_l" } else { "foot_r" }.into()),
            });
        }
        app.update();
    }
    assert_eq!(app.world.resource::<Limps>().heard(), 3);
    // NPC AI's own mover names its steps by side.
    for k in 0..4 {
        let (name, bone) = if k % 2 == 0 {
            ("footstep_left", "foot_l")
        } else {
            ("footstep_right", "foot_r")
        };
        app.world.write_message(AnimationEvent {
            entity: limper,
            name: name.into(),
            bone: Some(bone.into()),
        });
        app.update();
    }
    assert_eq!(app.world.resource::<Limps>().heard(), 5);
}
