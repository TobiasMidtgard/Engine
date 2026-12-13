//! A pilot on Vantress's high road, with the real physics: the kit's pieces as the city
//! script places them, marked by this crate, crossed by the movement module.

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_kit::pieces::layers;
use engine_kit::{KitPiece, Style};
use engine_movement::prelude::*;
use engine_world::LocomotionMode;
use engine_world::locomotion::{LocomotionState, MoveIntent};
use engine_world::physics::{Collider, RigidBody};
use engine_world::{SimulationFocus, WorldPlugin};

const DT: f64 = 1.0 / 60.0;
const L: Style = Style::Lacquer;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(WorldPlugin)
        .add_plugins(engine_physics::PhysicsPlugin)
        .add_plugins(MovementPlugin)
        .add_plugins(engine_kit::KitPlugin)
        .add_plugins(kit_moves::KitMovesPlugin);
    app.init_resource::<engine_assets::Assets<engine_render::Mesh>>();
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: DT });
    app.world.resource_mut::<FixedTime>().set_hz(60.0);
    app.world
        .spawn((Transform::default(), SimulationFocus::default()));
    app
}

fn run(app: &mut App, secs: f64) {
    app.update_n((secs / DT).round() as usize);
}

fn run_until(app: &mut App, max_secs: f64, mut done: impl FnMut(&mut World) -> bool) -> f64 {
    let mut t = 0.0;
    while t < max_secs {
        app.update();
        t += DT;
        if done(&mut app.world) {
            return t;
        }
    }
    t
}

/// A deck: a slab with its top at `top`, `size` across.
fn deck(app: &mut App, mid: DVec3, size: [f32; 2]) {
    app.world.spawn((
        Transform::from_translation(mid - DVec3::Y * 0.5),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(size[0] * 0.5, 0.5, size[1] * 0.5)),
    ));
}

fn kit(app: &mut App, piece: KitPiece, at: DVec3, yaw: f32) -> Entity {
    app.world
        .spawn((
            piece,
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(yaw)),
        ))
        .id()
}

/// A line as the city script hangs it (`rope_line`).
fn rope_line(app: &mut App, a: DVec3, b: DVec3, sag: f32, kind: u32) -> Entity {
    let d = b - a;
    let len = d.x.hypot(d.z);
    let mid = DVec3::new((a.x + b.x) * 0.5, a.y, (a.z + b.z) * 0.5);
    let mut line = KitPiece::new("line", L).flags(kind);
    line.size = [len as f32, sag, d.y as f32];
    kit(app, line, mid, (-d.z).atan2(d.x) as f32)
}

fn pilot(app: &mut App, at: DVec3) -> Entity {
    let e = app
        .world
        .spawn((Transform::from_translation(at), MovementProfile::pilot()))
        .id();
    app.update();
    app.world.get_mut::<Mover>(e).unwrap().variable_jump = true;
    e
}

fn intent(app: &mut App, e: Entity, f: impl FnOnce(&mut MoveIntent)) {
    f(&mut app.world.get_mut::<MoveIntent>(e).unwrap());
}

fn tap_jump(app: &mut App, e: Entity) {
    intent(app, e, |i| i.jump = true);
    app.update();
    intent(app, e, |i| i.jump = false);
}

/// Jump held for `secs`.
#[allow(dead_code)]
fn hold_jump(app: &mut App, e: Entity, secs: f64) {
    intent(app, e, |i| i.jump = true);
    run(app, secs);
    intent(app, e, |i| i.jump = false);
}

fn pos(w: &World, e: Entity) -> DVec3 {
    w.get::<Transform>(e).unwrap().translation
}

fn feet(w: &World, e: Entity) -> DVec3 {
    pos(w, e) - DVec3::Y * 0.9
}

fn mode(w: &World, e: Entity) -> LocomotionMode {
    w.get::<LocomotionState>(e).unwrap().mode
}

/// What the pilot is on or doing, in a word.
fn state(m: &Mover) -> &'static str {
    if m.zip.is_some() {
        "zip"
    } else if m.ladder.is_some() {
        "ladder"
    } else if m.line.is_some() {
        "line"
    } else if m.bar.is_some() {
        "bar"
    } else if m.pole.is_some() {
        "pole"
    } else if m.perch.is_some() {
        "perch"
    } else if m.hang.is_some() {
        "hang"
    } else if m.mantle.is_some() {
        "mantle"
    } else if m.vault.is_some() {
        "vault"
    } else if m.leap.is_some() {
        "leap"
    } else if m.runup.is_some() {
        "runup"
    } else if m.wall.is_some() {
        "wall"
    } else {
        "-"
    }
}

/// Runs `secs`, printing where the pilot is four times a second (for working a route out).
#[allow(dead_code)]
fn watch(app: &mut App, e: Entity, secs: f64, what: &str) {
    let n = (secs / DT).round() as usize;
    for k in 0..n {
        app.update();
        if k % 15 == 0 {
            let p = feet(&app.world, e);
            let m = app.world.get::<Mover>(e).unwrap();
            println!(
                "{what} {:5.2}s feet {:6.2} {:6.2} {:6.2} {:?} {} g{} v {:.1}",
                k as f64 * DT,
                p.x,
                p.y,
                p.z,
                mode(&app.world, e),
                state(m),
                m.grounded as u8,
                m.velocity.length(),
            );
            if let Some(t) = m.mantle {
                println!("    mantle to {:.2} {:.2} {:.2}", t.top.x, t.top.y, t.top.z);
            }
            if let Some(l) = m.leap {
                println!(
                    "    leap {:?} to {:.2} {:.2} {:.2}",
                    l.aim, l.to.x, l.to.y, l.to.z
                );
            }
        }
    }
}

fn mast(app: &mut App, at: DVec3, h: f32) -> Entity {
    kit(
        app,
        KitPiece::new("mast", L)
            .sized([0.0, h, 0.0])
            .flags(layers::NO_STAYS),
        at,
        0.0,
    )
}

/// Feet on the floor of a nest whose mast stands at `mast` and is `h` tall.
fn on_nest(w: &World, e: Entity, mast: DVec3, h: f64) -> bool {
    let p = feet(w, e);
    let m = w.get::<Mover>(e).unwrap();
    m.grounded && (p.y - (mast.y + h - 2.4)).abs() < 0.1 && (p.x - mast.x).hypot(p.z - mast.z) < 1.1
}

#[test]
fn a_pilot_climbs_a_masts_rungs_and_goes_round_the_rim_onto_its_nest() {
    let mut app = app();
    deck(&mut app, DVec3::ZERO, [30.0, 30.0]);
    mast(&mut app, DVec3::ZERO, 12.0);
    run(&mut app, 0.2);
    let c = pilot(&mut app, DVec3::new(0.0, 0.9, 3.0));
    // Forward held the whole way: onto the rungs, up them, out round the nest's rim and up
    // onto its floor.
    intent(&mut app, c, |i| i.direction = Vec3::NEG_Z);
    let mut seen = Vec::new();
    let secs = run_until(&mut app, 10.0, |w| {
        let m = w.get::<Mover>(c).unwrap();
        let now = state(m);
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        on_nest(w, c, DVec3::ZERO, 12.0)
    });
    assert!(
        secs < 8.0,
        "on the nest after {secs:.1} s, by way of {seen:?}"
    );
    for way in ["ladder", "hang", "mantle"] {
        assert!(seen.contains(&way), "{way} missing from {seen:?}");
    }
    // The rungs are stapled to the mast: the climber is held on them, not off beside it.
    let rungs = seen.iter().position(|s| *s == "ladder").unwrap();
    assert!(rungs < seen.iter().position(|s| *s == "hang").unwrap());
    // It stays there: the rungs are not grabbed again from the floor they end at, and the
    // mast's cap over the nest is no ledge to climb on to.
    run(&mut app, 0.6);
    let m = app.world.get::<Mover>(c).unwrap();
    assert!(m.ladder.is_none() && m.hang.is_none() && m.mantle.is_none());
    intent(&mut app, c, |i| i.direction = Vec3::ZERO);
    run(&mut app, 1.0);
    assert!(
        on_nest(&app.world, c, DVec3::ZERO, 12.0),
        "{:?}",
        feet(&app.world, c)
    );
}

#[test]
fn from_a_nest_a_held_jump_lands_on_the_tightrope_and_it_is_walked_to_the_next_nest() {
    let mut app = app();
    deck(&mut app, DVec3::ZERO, [80.0, 30.0]);
    let (a, b) = (DVec3::new(-10.0, 0.0, 0.0), DVec3::new(10.0, 0.0, 0.0));
    mast(&mut app, a, 12.0);
    mast(&mut app, b, 12.6);
    // As the city hangs it: mast top to mast top, 0.8 m under their caps.
    rope_line(
        &mut app,
        DVec3::new(-10.0, 11.2, 0.0),
        DVec3::new(10.0, 11.8, 0.0),
        0.25,
        layers::TIGHTROPE,
    );
    run(&mut app, 0.2);
    let c = pilot(&mut app, DVec3::new(-9.45, 9.6 + 0.9, 0.5));
    run(&mut app, 0.5);
    assert!(on_nest(&app.world, c, a, 12.0));
    // The rope starts at head height over the nest: a held jump toward it lands on it (not
    // on the yard over the nest, which has no room to hang from, nor on the nest itself).
    intent(&mut app, c, |i| {
        i.direction = Vec3::new(1.0, 0.0, -0.4).normalize();
        i.jump = true;
    });
    let secs = run_until(&mut app, 1.5, |w| w.get::<Mover>(c).unwrap().line.is_some());
    assert!(secs < 1.2, "on the rope after {secs:.2} s");
    intent(&mut app, c, |i| {
        i.jump = false;
        i.direction = Vec3::X;
    });
    // Walked with balance, the rope giving under the feet, to its far end; there a step
    // down onto the next nest.
    let mut lowest = f64::MAX;
    let secs = run_until(&mut app, 16.0, |w| {
        if w.get::<Mover>(c).unwrap().line.is_some() {
            lowest = lowest.min(feet(w, c).y);
        }
        on_nest(w, c, b, 12.6)
    });
    assert!(
        secs < 14.0,
        "on the far nest after {secs:.1} s: {:?}",
        feet(&app.world, c)
    );
    assert!(lowest < 11.2 && lowest > 10.6, "sagged to {lowest:.2}");
}

#[test]
fn a_hop_on_a_nest_catches_the_zip_line_and_rides_it_down() {
    let mut app = app();
    deck(&mut app, DVec3::ZERO, [120.0, 30.0]);
    let a = DVec3::new(-10.0, 0.0, 0.0);
    mast(&mut app, a, 14.0);
    let line = rope_line(
        &mut app,
        DVec3::new(-10.0, 13.2, 0.0),
        DVec3::new(20.0, 5.0, 0.0),
        0.4,
        layers::ZIPLINE,
    );
    run(&mut app, 0.2);
    // The line's piece stands under its middle: the zip line itself starts at the mast.
    let zip = app
        .world
        .get::<Children>(line)
        .unwrap()
        .iter()
        .find(|&e| app.world.get::<engine_movement::Zipline>(e).is_some())
        .expect("a zip line on the piece");
    let start = app.world.get::<GlobalTransform>(zip).unwrap().translation();
    assert!(
        start.distance(DVec3::new(-10.0, 13.2, 0.0)) < 0.01,
        "{start:?}"
    );
    let c = pilot(&mut app, DVec3::new(-9.4, 11.6 + 0.9, 0.3));
    run(&mut app, 0.5);
    assert!(on_nest(&app.world, c, a, 14.0));
    intent(&mut app, c, |i| {
        i.direction = Vec3::new(1.0, 0.0, -0.3).normalize()
    });
    tap_jump(&mut app, c);
    intent(&mut app, c, |i| i.direction = Vec3::X);
    let secs = run_until(&mut app, 1.5, |w| w.get::<Mover>(c).unwrap().zip.is_some());
    assert!(secs < 1.0, "caught after {secs:.2} s");
    // Down it, faster and faster, and off before the far end.
    let mut fastest = 0f32;
    run_until(&mut app, 8.0, |w| {
        let m = w.get::<Mover>(c).unwrap();
        fastest = fastest.max(m.velocity.length());
        m.zip.is_none()
    });
    let p = feet(&app.world, c);
    assert!(fastest > 12.0, "{fastest:.1} m/s");
    assert!(p.x > 14.0 && p.x < 20.0, "let go at {p:?}");
}

#[test]
fn a_zip_line_to_another_masts_nest_brakes_and_sets_its_rider_down_on_it() {
    let mut app = app();
    deck(&mut app, DVec3::ZERO, [120.0, 30.0]);
    let (a, b) = (DVec3::new(-10.0, 0.0, 0.0), DVec3::new(16.0, 0.0, 6.0));
    mast(&mut app, a, 14.0);
    mast(&mut app, b, 9.0);
    // Nest to nest, each end at the mast's line height (0.8 m under its top).
    rope_line(
        &mut app,
        DVec3::new(-10.0, 13.2, 0.0),
        DVec3::new(16.0, 8.2, 6.0),
        0.4,
        layers::ZIPLINE,
    );
    run(&mut app, 0.2);
    let c = pilot(&mut app, DVec3::new(-9.4, 11.6 + 0.9, 0.3));
    run(&mut app, 0.5);
    assert!(on_nest(&app.world, c, a, 14.0));
    let along = Vec3::new(26.0, 0.0, 6.0).normalize();
    intent(&mut app, c, |i| i.direction = along);
    tap_jump(&mut app, c);
    let secs = run_until(&mut app, 1.5, |w| w.get::<Mover>(c).unwrap().zip.is_some());
    assert!(secs < 1.0, "caught after {secs:.2} s");
    // No stick from here: the line does the rest.
    intent(&mut app, c, |i| i.direction = Vec3::ZERO);
    let mut fastest = 0f32;
    run_until(&mut app, 8.0, |w| {
        let m = w.get::<Mover>(c).unwrap();
        fastest = fastest.max(m.velocity.length());
        m.zip.is_none()
    });
    assert!(fastest > 10.0, "{fastest:.1} m/s");
    let secs = run_until(&mut app, 2.0, |w| on_nest(w, c, b, 9.0));
    assert!(
        secs < 1.5,
        "on the far nest after {secs:.1} s: {:?}",
        feet(&app.world, c)
    );
    // And it stays there.
    run(&mut app, 1.0);
    assert!(on_nest(&app.world, c, b, 9.0), "{:?}", feet(&app.world, c));
}

#[test]
fn a_jump_under_a_zip_line_goes_for_the_line_and_not_for_a_post_below() {
    use engine_movement::markup::{Feature, Way, mark};
    let mut app = app();
    deck(&mut app, DVec3::ZERO, [120.0, 30.0]);
    let a = DVec3::new(-10.0, 0.0, 0.0);
    mast(&mut app, a, 14.0);
    rope_line(
        &mut app,
        DVec3::new(-10.0, 13.2, 0.0),
        DVec3::new(20.0, 5.0, 0.0),
        0.4,
        layers::ZIPLINE,
    );
    // A lantern post on the deck under the line, four meters out: a perch a leap from the
    // nest reaches, right where the stick points.
    let post = app
        .world
        .spawn(Transform::from_translation(DVec3::new(-5.5, 0.0, 0.4)))
        .id();
    let mut commands = app.world.commands();
    mark(
        &mut commands,
        post,
        [Feature::point(Way::Perch, Vec3::new(0.0, 2.4, 0.0), 0.3)],
    );
    app.world.flush();
    run(&mut app, 0.2);
    // Beside the line's start, a step along it; the stick along the line, and jump.
    let c = pilot(&mut app, DVec3::new(-9.5, 11.6 + 0.9, 0.35));
    run(&mut app, 0.5);
    assert!(on_nest(&app.world, c, a, 14.0));
    intent(&mut app, c, |i| i.direction = Vec3::X);
    tap_jump(&mut app, c);
    let secs = run_until(&mut app, 1.5, |w| {
        let m = w.get::<Mover>(c).unwrap();
        assert!(m.leap.is_none(), "a leap at the post below");
        m.zip.is_some()
    });
    assert!(secs < 1.0, "caught after {secs:.2} s");
    // Standing under the line on the nest with the stick idle, a jump goes up into it too
    // (the way the camera looks).
    let c = pilot(&mut app, DVec3::new(-9.5, 11.6 + 0.9, -0.35));
    run(&mut app, 0.5);
    intent(&mut app, c, |i| i.look = Some(Vec3::X));
    tap_jump(&mut app, c);
    let secs = run_until(&mut app, 1.5, |w| w.get::<Mover>(c).unwrap().zip.is_some());
    assert!(secs < 1.0, "stick idle: caught after {secs:.2} s");
}

#[test]
fn a_rope_bridge_is_run_across_and_its_hand_ropes_are_ropes_to_walk() {
    let mut app = app();
    deck(&mut app, DVec3::new(-16.0, 0.0, 0.0), [20.0, 12.0]);
    deck(&mut app, DVec3::new(16.0, 0.0, 0.0), [20.0, 12.0]);
    let bridge = kit(
        &mut app,
        KitPiece::new("rope_bridge", L).sized(engine_kit::catalog::span_size(
            "rope_bridge",
            12.0,
            0.0,
        )),
        DVec3::ZERO,
        0.0,
    );
    run(&mut app, 0.2);
    let ropes = app
        .world
        .get::<Children>(bridge)
        .unwrap()
        .iter()
        .filter(|&e| {
            app.world
                .get::<engine_movement::TraversalElement>(e)
                .is_some_and(|t| t.kind == engine_movement::ElementKind::Tightrope)
        })
        .count();
    assert_eq!(ropes, 2);
    let c = pilot(&mut app, DVec3::new(-9.0, 0.9, 0.0));
    intent(&mut app, c, |i| {
        i.direction = Vec3::X;
        i.sprint = true;
    });
    let mut lowest = f64::MAX;
    let mut airborne = 0;
    let secs = run_until(&mut app, 4.0, |w| {
        let p = feet(w, c);
        if p.x.abs() < 5.5 {
            lowest = lowest.min(p.y);
            airborne += !w.get::<Mover>(c).unwrap().grounded as u32;
        }
        p.x > 9.0
    });
    assert!(secs < 2.6, "across in {secs:.1} s");
    // Down into the sag and up out of it with the feet on the planks.
    assert!(lowest < -0.4 && lowest > -0.7, "{lowest:.2}");
    assert!(airborne < 6, "off the planks for {airborne} steps");
    assert!(feet(&app.world, c).y.abs() < 0.1);
}

fn scaffold_on_a_wall(app: &mut App) {
    deck(app, DVec3::ZERO, [40.0, 40.0]);
    // A wall 9 m high behind the scaffold (its outside face at z = 0).
    app.world.spawn((
        Transform::from_xyz(0.0, 4.5, -0.5),
        RigidBody::fixed(),
        Collider::cuboid(Vec3::new(4.0, 4.5, 0.5)),
    ));
    kit(
        app,
        KitPiece::new("scaffold", L).sized([4.0, 9.0, 1.1]),
        DVec3::ZERO,
        0.0,
    );
    run(app, 0.2);
}

#[test]
fn a_running_jump_at_a_scaffold_goes_up_onto_its_first_lift() {
    let mut app = app();
    scaffold_on_a_wall(&mut app);
    let c = pilot(&mut app, DVec3::new(0.0, 0.9, 7.0));
    intent(&mut app, c, |i| {
        i.direction = Vec3::NEG_Z;
        i.sprint = true;
    });
    run_until(&mut app, 2.0, |w| pos(w, c).z < 4.6);
    intent(&mut app, c, |i| i.jump = true);
    // The lift is planks with nothing under them: its edge is caught all the same.
    let secs = run_until(&mut app, 1.5, |w| {
        w.get::<Mover>(c).unwrap().grounded && (feet(w, c).y - 3.0).abs() < 0.1
    });
    assert!(
        secs < 1.0,
        "on the lift after {secs:.2} s: {:?}",
        feet(&app.world, c)
    );
    assert!(triggered_mantle(&app, c));
}

fn triggered_mantle(app: &App, c: Entity) -> bool {
    // (Stood on the planks between their edge and the wall.)
    let p = feet(&app.world, c);
    (0.2..1.5).contains(&p.z)
}

#[test]
fn a_scaffolds_standard_is_climbed_and_stepped_off_onto_each_lift() {
    let mut app = app();
    scaffold_on_a_wall(&mut app);
    let c = pilot(&mut app, DVec3::new(-1.9, 0.9, 6.0));
    intent(&mut app, c, |i| i.direction = Vec3::NEG_Z);
    run_until(&mut app, 3.0, |w| pos(w, c).z < 2.6);
    // A jump at the corner pole catches it; the stick toward it climbs.
    tap_jump(&mut app, c);
    let secs = run_until(&mut app, 1.5, |w| w.get::<Mover>(c).unwrap().pole.is_some());
    assert!(secs < 1.0, "on the pole after {secs:.2} s");
    let pole = app.world.get::<Mover>(c).unwrap().pole.unwrap().axis;
    let to_pole = |w: &World| {
        let d = pole - pos(w, c);
        Vec3::new(d.x as f32, 0.0, d.z as f32)
    };
    for lift in [3.0, 6.0, 9.0] {
        // Up until the lift is at the hips, then jump toward it: off the pole onto the planks.
        let secs = run_until(&mut app, 6.0, |w| {
            w.get::<Mover>(c).unwrap().pole.is_some() && feet(w, c).y > lift - 1.25
        });
        assert!(
            secs < 5.0,
            "below the lift at {lift} m: {:?}",
            feet(&app.world, c)
        );
        intent(&mut app, c, |i| i.direction = Vec3::NEG_Z);
        tap_jump(&mut app, c);
        let secs = run_until(&mut app, 1.5, |w| {
            w.get::<Mover>(c).unwrap().grounded && (feet(w, c).y - lift).abs() < 0.1
        });
        assert!(
            secs < 1.2,
            "on the lift at {lift} m: {:?}",
            feet(&app.world, c)
        );
        if lift < 9.0 {
            // Back out to the pole: turn, a hop at it from the planks, and up again.
            let at = to_pole(&app.world).normalize();
            intent(&mut app, c, |i| i.direction = at);
            run_until(&mut app, 1.5, |w| to_pole(w).length() < 0.6);
            tap_jump(&mut app, c);
            let secs = run_until(&mut app, 1.5, |w| w.get::<Mover>(c).unwrap().pole.is_some());
            assert!(
                secs < 1.2,
                "back on the pole from {lift} m: {:?}",
                feet(&app.world, c)
            );
            // Caught from the planks' side, under the next lift: the stick toward the pole
            // takes him round it to the open side and on up.
            let toward = -app.world.get::<Mover>(c).unwrap().pole.unwrap().out;
            intent(&mut app, c, |i| i.direction = toward);
        }
    }
}

#[test]
fn a_bare_beam_between_two_houses_is_dropped_onto_and_run() {
    let mut app = app();
    deck(&mut app, DVec3::ZERO, [60.0, 40.0]);
    // Two houses' walls 5 m apart with roofs at 6 m; the beam at 4 m between them.
    for x in [-7.5f64, 7.5] {
        app.world.spawn((
            Transform::from_xyz(x, 3.0, 0.0),
            RigidBody::fixed(),
            Collider::cuboid(Vec3::new(5.0, 3.0, 5.0)),
        ));
    }
    kit(
        &mut app,
        KitPiece::new("catwalk", L)
            .sized([6.1, 0.2, 0.4])
            .flags(layers::NO_RAIL),
        DVec3::new(0.0, 4.0, 0.0),
        0.0,
    );
    run(&mut app, 0.2);
    // Off the roof's edge a little to one side of the beam two meters below.
    let c = pilot(&mut app, DVec3::new(-5.0, 6.9, 0.3));
    intent(&mut app, c, |i| i.direction = Vec3::X);
    let secs = run_until(&mut app, 2.0, |w| w.get::<Mover>(c).unwrap().line.is_some());
    assert!(secs < 1.5, "on the beam after {secs:.2} s");
    let mut fastest = 0f32;
    run_until(&mut app, 2.0, |w| {
        let m = w.get::<Mover>(c).unwrap();
        fastest = fastest.max(m.velocity.length());
        feet(w, c).x > 1.8
    });
    let p = feet(&app.world, c);
    assert!(
        p.x > 1.8 && (p.y - 4.0).abs() < 0.1 && p.z.abs() < 0.1,
        "{p:?}"
    );
    assert!(fastest > 4.5, "run, not teetered along: {fastest:.1} m/s");
}

#[test]
fn pieces_are_marked_as_built_marked_again_when_they_change_and_ghosts_are_not() {
    use engine_movement::markup::Marked;
    let mut app = app();
    let marks = |app: &App, e: Entity| -> usize {
        app.world.get::<Children>(e).map_or(0, |c| {
            c.iter()
                .filter(|&c| app.world.get::<Marked>(c).is_some())
                .count()
        })
    };
    let m = mast(&mut app, DVec3::ZERO, 12.0);
    let pile = kit(&mut app, KitPiece::new("pile", L), DVec3::X * 5.0, 0.0);
    let ghost = app
        .world
        .spawn((
            KitPiece::new("pile", L),
            engine_kit::KitGhost,
            Transform::from_xyz(8.0, 0.0, 0.0),
        ))
        .id();
    let lanterns = rope_line(
        &mut app,
        DVec3::new(0.0, 5.0, 4.0),
        DVec3::new(8.0, 5.0, 4.0),
        0.5,
        layers::LANTERNS,
    );
    run(&mut app, 0.2);
    // A mast: its rungs, its nest, its yard.
    assert_eq!(marks(&app, m), 3);
    assert_eq!(marks(&app, pile), 1);
    assert_eq!(marks(&app, ghost), 0, "a piece still being placed");
    assert_eq!(
        marks(&app, lanterns),
        0,
        "paper lanterns are not a rope to walk"
    );
    // The pile becomes a tightrope: one rope, and the perch is gone.
    let mut line = KitPiece::new("line", L).flags(layers::TIGHTROPE);
    line.size = [8.0, 0.3, 0.0];
    *app.world.get_mut::<KitPiece>(pile).unwrap() = line;
    run(&mut app, 0.2);
    assert_eq!(marks(&app, pile), 1);
    let kinds: Vec<_> = app
        .world
        .get::<Children>(pile)
        .unwrap()
        .iter()
        .filter_map(|c| app.world.get::<engine_movement::TraversalElement>(c))
        .map(|t| t.kind)
        .collect();
    assert_eq!(kinds, vec![engine_movement::ElementKind::Tightrope]);
}
