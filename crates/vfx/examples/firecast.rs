//! Fire spells as a player sees them: a caster on a meadow in afternoon sun, seen from behind,
//! throwing fire at a post down the field the way the magic module does it (a `SpellLook` bolt
//! flying at 26 m/s, `SpellCue::Beam` every half second for a held jet, `SpellCue::Cone`,
//! `SpellCue::Impact`). Half the field has a dark hedge behind it and half open sky, since fire
//! has to read against both.
//!
//! ```sh
//! cargo run -p engine_vfx --release --example firecast -- out_dir
//! FIRECAST_SHOT=jet,bolt FIRECAST_SIZE=2560x1440 cargo run ... -- out_dir
//! ```
//!
//! `FIRECAST_SHOT` picks from `jet`, `bolt`, `hit`, `late` (the hit half a second on), `cone`
//! and `charge` (all by default); `FIRECAST_LOOK` the look (`fire`); `FIRECAST_ELEV` the sun's
//! height in degrees (17), `FIRECAST_VIEW` `side` (the default) or `behind` (over the caster's
//! shoulder), `FIRECAST_EV` a fixed exposure (auto when unset),
//! `FIRECAST_AT` the seconds into a shot to draw it at (each shot has its own moment),
//! `FIRECAST_SIZE=1280x720`. Needs a GPU or lavapipe.

use engine_core::math::{DVec3, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_render::prelude::*;
use engine_render::{RenderDisabled, capture_now};
use engine_vfx::prelude::*;
use engine_world::magic::{SpellCue, SpellLook, SpellRole};

const STEP: f64 = 1.0 / 60.0;
const HAND: DVec3 = DVec3::new(-1.2, 1.35, -0.45);
const TARGET: DVec3 = DVec3::new(4.0, 1.2, -7.5);
const BOLT_SPEED: f64 = 26.0;

fn var<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(default)
}

fn block(w: &mut World, at: [f64; 3], size: [f32; 3], color: u32) {
    w.spawn((
        Transform::from_xyz(at[0], at[1], at[2]),
        MeshRenderer::new(
            Shape::Cuboid { size },
            StandardMaterial::hex(color).with_roughness(0.9),
        ),
    ));
}

fn main() {
    let dir = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "screenshots/vfx/firecast".into()),
    );
    std::fs::create_dir_all(&dir).expect("create the output folder");
    let (width, height) = std::env::var("FIRECAST_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
        })
        .unwrap_or((1280, 720));
    let elevation: f32 = var("FIRECAST_ELEV", 17.0);
    let look: String = var("FIRECAST_LOOK", "fire".to_string());
    let view: String = var("FIRECAST_VIEW", "side".to_string());
    let shots: String = var("FIRECAST_SHOT", "jet,bolt,hit,late,cone,charge".to_string());

    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    {
        let mut w = app.world.resource_mut::<Window>();
        w.width = width;
        w.height = height;
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((RenderPlugin, VfxPlugin));
    let w = &mut app.world;
    // Afternoon sun from the right and a little behind the camera.
    let e = elevation.to_radians() as f64;
    let toward_sun = DVec3::new(0.8 * e.cos(), e.sin(), 0.6 * e.cos());
    w.spawn((
        DirectionalLight {
            color: [1.0, 0.86, 0.68],
            illuminance: 60_000.0,
            ..Default::default()
        },
        Transform::default().looking_at(-toward_sun, Vec3::Y),
    ));
    w.spawn((
        Transform::default(),
        MeshRenderer::new(
            Shape::Plane {
                size: [300.0, 300.0],
                subdivisions: 1,
            },
            StandardMaterial::hex(0x4a6a2a).with_roughness(0.95),
        ),
    ));
    // The caster (body, head, raised arm), the post it throws at, and a hedge behind the left
    // half of the field.
    block(w, [-1.5, 0.75, 0.0], [0.5, 1.5, 0.3], 0x5a4a3a);
    block(w, [-1.5, 1.68, 0.0], [0.24, 0.26, 0.24], 0x8a6a50);
    block(w, [-1.3, 1.35, -0.25], [0.12, 0.12, 0.5], 0x5a4a3a);
    block(
        w,
        [TARGET.x, 0.9, TARGET.z - 0.3],
        [0.5, 1.8, 0.3],
        0x7a2a22,
    );
    block(w, [-14.0, 3.0, -30.0], [40.0, 6.0, 3.0], 0x1e3a1a);
    let mut camera = Camera::perspective(50.0);
    if let Ok(ev) = std::env::var("FIRECAST_EV") {
        camera.exposure = Exposure::Manual {
            ev100: ev.trim().parse().expect("FIRECAST_EV is a number"),
        };
    }
    w.spawn((
        camera,
        if view == "behind" {
            // Over the caster's shoulder, as the player sees it.
            Transform::from_xyz(-0.3, 2.2, 4.4).looking_at(DVec3::new(1.6, 1.2, -4.5), Vec3::Y)
        } else {
            // From the side, the whole flight across the picture.
            Transform::from_xyz(8.4, 1.9, 1.6).looking_at(DVec3::new(1.5, 1.3, -4.1), Vec3::Y)
        },
    ));
    app.update();
    if let Some(d) = app.world.get_resource::<RenderDisabled>() {
        eprintln!("no GPU: {}", d.0);
        return;
    }

    let to_target = (TARGET - HAND).normalize();
    let color = [1.0, 0.5, 0.2];
    for shot in shots.split(',').map(str::trim) {
        // What plays, as a function of the frame, and how long until the picture.
        let secs: f64 = match shot {
            "jet" => 1.3,
            "bolt" => 0.26,
            "hit" => 0.1,
            "late" => 0.55,
            "cone" => 0.3,
            "charge" => 0.8,
            other => {
                eprintln!("unknown shot {other}");
                continue;
            }
        };
        // `FIRECAST_AT`: seconds into the shot instead of its usual moment.
        let secs: f64 = var("FIRECAST_AT", secs);
        let frames = (secs / STEP).ceil() as u32;
        // A big picture is slow on a software GPU: play at a quarter of the size and draw the
        // last frames in full, enough of them for the anti-aliasing's history to sharpen.
        let full = if width > 1280 { 16 } else { frames };
        let mut carried = Vec::new();
        match shot {
            "bolt" => carried.push(
                app.world
                    .spawn((
                        Transform::from_translation(HAND),
                        SpellLook {
                            look: look.clone(),
                            role: SpellRole::Bolt,
                            scale: 1.0,
                            color,
                            power_j: 1000.0,
                        },
                    ))
                    .id(),
            ),
            "charge" => carried.push(
                app.world
                    .spawn((
                        Transform::from_translation(HAND),
                        ParticleEffect::new(format!("spell.{look}.charge")),
                    ))
                    .id(),
            ),
            "hit" | "late" => {
                app.world.write_message(SpellCue::Impact {
                    at: TARGET,
                    normal: (-to_target).as_vec3(),
                    look: look.clone(),
                    scale: 1.0,
                    color,
                });
            }
            "cone" => {
                app.world.write_message(SpellCue::Cone {
                    at: HAND,
                    dir: to_target.as_vec3(),
                    look: look.clone(),
                    range_m: 7.0,
                });
            }
            _ => {}
        }
        for f in 0..frames {
            let t = f as f64 * STEP;
            // A held jet: magic sends the beam again every half second.
            if shot == "jet" && f % 30 == 0 {
                app.world.write_message(SpellCue::Beam {
                    from: HAND,
                    to: TARGET,
                    look: look.clone(),
                    width_m: 0.12,
                    secs: 0.5,
                });
            }
            if shot == "bolt" {
                let at = HAND + to_target * (BOLT_SPEED * t);
                *app.world.get_mut::<Transform>(carried[0]).unwrap() =
                    Transform::from_translation(at);
            }
            let small = f + full < frames;
            let mut w = app.world.resource_mut::<Window>();
            let size = if small {
                (width / 4, height / 4)
            } else {
                (width, height)
            };
            if (w.width, w.height) != size {
                (w.width, w.height) = size;
            }
            app.update();
        }
        let path = dir.join(format!("{shot}.png"));
        match capture_now(&mut app.world, &path) {
            Ok(_) => println!("{}", path.display()),
            Err(e) => eprintln!("{e}"),
        }
        for entity in carried {
            app.world.despawn(entity);
        }
        // Let every particle die before the next shot.
        let mut w = app.world.resource_mut::<Window>();
        (w.width, w.height) = (width / 4, height / 4);
        for _ in 0..(4.0 / STEP).ceil() as u32 {
            app.update();
        }
    }
}
