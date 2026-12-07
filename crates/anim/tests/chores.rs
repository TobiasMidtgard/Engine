//! Villagers at their spots: NPC schedules raise a parameter named by the spot's action
//! (`sit`, `sleep`, `hammer`, `hoe`, `lean`) while a person uses it, and `climb` while it
//! crosses a ladder; the person sits down on the seat behind the spot and gets up again,
//! lies down in bed and gets out, strikes at an anvil with a hammer in the fist, hoes, leans
//! on a wall, and climbs. (With or without the fetched motion capture: the posed clips stand
//! in with the same names, and these hold for both.)

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{
    ANVIL_FACE, CLIMB, HAMMER, HOE, LEAN, MATTRESS_HEIGHT, SEAT_BACK, SEAT_HEIGHT, SIT, SLEEP,
};
use engine_anim::tools::{Tool, WorkTool};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationParams, BodyRequest, SkeletonPose};

const STEP: f64 = 1.0 / 60.0;

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((WorldPlugin, AnimationPlugin));
    app
}

fn person(app: &mut App) -> Entity {
    let t = Transform::default();
    let e = app
        .world
        .spawn((
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(5),
            AnimationParams::default(),
        ))
        .id();
    run(app, 0.5);
    e
}

fn run(app: &mut App, secs: f64) {
    for _ in 0..(secs / STEP).round() as usize {
        app.update();
    }
}

fn set(app: &mut App, e: Entity, param: &str, value: f32) {
    app.world
        .get_mut::<AnimationParams>(e)
        .unwrap()
        .set(param, value);
}

fn bone(app: &App, e: Entity, name: &str) -> Vec3 {
    let p = app.world.get::<SkeletonPose>(e).expect("a pose");
    p.bones[p.index_of(name).expect(name)].translation
}

/// Each named bone's positions over `secs`, a frame apart.
fn track(app: &mut App, e: Entity, names: &[&str], secs: f64) -> Vec<Vec<Vec3>> {
    let mut out = vec![Vec::new(); names.len()];
    for _ in 0..(secs / STEP).round() as usize {
        app.update();
        for (o, n) in out.iter_mut().zip(names) {
            o.push(bone(app, e, n));
        }
    }
    out
}

#[test]
fn a_villager_sits_down_on_the_seat_behind_the_spot_and_gets_up_again() {
    let mut app = app();
    let e = person(&mut app);
    set(&mut app, e, SIT, 1.0);
    run(&mut app, 3.5);
    let hips = bone(&app, e, "hips");
    eprintln!("seated hips {hips}");
    assert!(
        (hips.y - SEAT_HEIGHT).abs() < 0.15 && hips.y > SEAT_HEIGHT,
        "the hips rest on the seat: {hips}"
    );
    assert!(
        (hips.z - SEAT_BACK).abs() < 0.12 && hips.x.abs() < 0.12,
        "over its middle: {hips}"
    );
    for foot in ["foot_l", "foot_r"] {
        let f = bone(&app, e, foot);
        assert!(
            f.y < 0.15 && f.z < hips.z - 0.2,
            "{foot} on the floor in front: {f}"
        );
    }
    set(&mut app, e, SIT, 0.0);
    run(&mut app, 2.5);
    let hips = bone(&app, e, "hips");
    assert!(hips.y > 0.85, "standing again: {hips}");
}

#[test]
fn a_villager_lies_down_in_bed_on_its_back_and_gets_out_again() {
    let mut app = app();
    let e = person(&mut app);
    set(&mut app, e, SLEEP, 1.0);
    run(&mut app, 4.0);
    let (hips, head) = (bone(&app, e, "hips"), bone(&app, e, "head"));
    let feet = bone(&app, e, "foot_l");
    eprintln!("asleep hips {hips} head {head} feet {feet}");
    assert!(
        hips.y > MATTRESS_HEIGHT && hips.y < MATTRESS_HEIGHT + 0.2,
        "lying on the mattress: {hips}"
    );
    assert!(
        head.z > hips.z + 0.4 && head.y < MATTRESS_HEIGHT + 0.35,
        "head toward +Z on the pillow: {head}"
    );
    assert!(
        feet.z < hips.z - 0.6 && feet.y > MATTRESS_HEIGHT,
        "feet toward −Z: {feet}"
    );
    set(&mut app, e, SLEEP, 0.0);
    run(&mut app, 3.0);
    assert!(bone(&app, e, "hips").y > 0.85, "up again");
}

#[test]
fn a_smith_strikes_the_anvil_with_a_hammer_in_the_fist() {
    let mut app = app();
    let e = person(&mut app);
    set(&mut app, e, HAMMER, 1.0);
    run(&mut app, 1.5);
    assert_eq!(
        app.world.get::<WorkTool>(e).and_then(|t| t.tool),
        Some(Tool::Hammer),
        "a hammer in hand"
    );
    let t = track(&mut app, e, &["hand_r", "hand_l"], 1.2);
    let low = t[0].iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let high = t[0].iter().map(|p| p.y).fold(f32::MIN, f32::max);
    let tongs = t[1][0];
    eprintln!("fist {low}..{high}, tongs {tongs}");
    assert!(
        high - low > 0.3,
        "blows from over the shoulder: {low}..{high}"
    );
    let strike = t[0]
        .iter()
        .copied()
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    assert!(
        strike.distance(ANVIL_FACE) < 0.4 && strike.y > ANVIL_FACE.y,
        "down onto the anvil: {strike}"
    );
    assert!(
        tongs.distance(ANVIL_FACE) < 0.4,
        "the other hand holds the work: {tongs}"
    );
    set(&mut app, e, HAMMER, 0.0);
    run(&mut app, 0.5);
    assert_eq!(
        app.world.get::<WorkTool>(e).and_then(|t| t.tool),
        None,
        "put away"
    );
}

#[test]
fn a_villager_hoes_leans_on_a_wall_and_climbs_a_ladder() {
    let mut app = app();
    let e = person(&mut app);
    set(&mut app, e, HOE, 1.0);
    run(&mut app, 1.5);
    assert_eq!(
        app.world.get::<WorkTool>(e).and_then(|t| t.tool),
        Some(Tool::Hoe)
    );
    let t = track(&mut app, e, &["hand_r"], 2.0);
    let (near, far) = t[0]
        .iter()
        .fold((f32::MIN, f32::MAX), |(a, b), p| (a.max(p.z), b.min(p.z)));
    eprintln!("hoe fist z {far}..{near}");
    assert!(
        near - far > 0.12 && far < -0.2,
        "strokes out in front: {far}..{near}"
    );
    set(&mut app, e, HOE, 0.0);
    set(&mut app, e, LEAN, 1.0);
    run(&mut app, 2.0);
    let (hips, head) = (bone(&app, e, "hips"), bone(&app, e, "head"));
    eprintln!("leaning hips {hips} head {head}");
    assert!(
        hips.z > 0.0 && head.z > 0.0,
        "back against the wall: {hips} {head}"
    );
    set(&mut app, e, LEAN, 0.0);
    run(&mut app, 1.0);
    // Up a ladder: the entity rises; hands go up over the head in turn, the feet lift.
    set(&mut app, e, CLIMB, 1.0);
    let mut hands = Vec::new();
    let mut feet = Vec::new();
    for _ in 0..240 {
        app.world.get_mut::<Transform>(e).unwrap().translation.y += 0.4 * STEP;
        app.update();
        hands.push(bone(&app, e, "hand_l").y.max(bone(&app, e, "hand_r").y));
        feet.push(bone(&app, e, "foot_l").y.max(bone(&app, e, "foot_r").y));
    }
    let top = hands[60..].iter().copied().fold(f32::MIN, f32::max);
    let lift = feet[60..].iter().copied().fold(f32::MIN, f32::max);
    eprintln!("ladder hands up to {top}, feet up to {lift}");
    assert!(
        top > 1.5,
        "a hand reaches over the head for the next rung: {top}"
    );
    assert!(lift > 0.35, "a foot lifts to the next rung: {lift}");
}

/// A person of their own proportions (`BodyFit`, as the character module writes it): short or
/// tall, they lie on the same mattress and sit on the same seat. The furniture is built to
/// [`MATTRESS_HEIGHT`] and [`SEAT_HEIGHT`], not to the person.
#[test]
fn people_of_every_size_lie_on_the_mattress_and_sit_on_the_seat() {
    use engine_world::animation::BonePose;
    use engine_world::character::BodyFit;
    let mut app = app();
    let builds = [0.8f32, 1.0, 1.18];
    // Generated people on the stock skeleton the whole time (a fetched model, loading in the
    // background, would take its own skeleton halfway through).
    let people: Vec<Entity> = builds
        .iter()
        .map(|_| {
            let t = Transform::default();
            app.world
                .spawn((
                    t,
                    GlobalTransform::from(t),
                    BodyRequest::new("human").with_model("anim/characters/unfetched.glb"),
                    AnimationParams::default(),
                ))
                .id()
        })
        .collect();
    run(&mut app, 0.5);
    let stock = app
        .world
        .get::<engine_anim::Animator>(people[0])
        .unwrap()
        .skeleton
        .clone();
    for (&k, &e) in builds.iter().zip(&people) {
        if k == 1.0 {
            continue;
        }
        let fit = BodyFit {
            names: stock.names.to_vec(),
            parents: stock.parents.to_vec(),
            rest: stock
                .rest_model
                .iter()
                .map(|x| BonePose {
                    translation: x.t * k,
                    rotation: x.r,
                    scale: Vec3::ONE,
                })
                .collect(),
            height: 1.75 * k,
        };
        app.world.entity_mut(e).insert(fit);
    }
    run(&mut app, 0.3);
    for (param, low, high) in [
        (SLEEP, MATTRESS_HEIGHT, MATTRESS_HEIGHT + 0.16),
        (SIT, SEAT_HEIGHT, SEAT_HEIGHT + 0.14),
    ] {
        for &e in &people {
            set(&mut app, e, param, 1.0);
        }
        run(&mut app, 4.0);
        for (&k, &e) in builds.iter().zip(&people) {
            let hips = bone(&app, e, "hips");
            eprintln!("{param} build {k}: hips {hips}");
            assert!(
                hips.y > low && hips.y < high,
                "{param}, a build of {k}: the hips at {hips}"
            );
        }
        for &e in &people {
            set(&mut app, e, param, 0.0);
        }
        run(&mut app, 3.0);
    }
    // Kneeling on the floor, the hips stand in proportion to the legs (not the stock height
    // moved by the build's difference, which sinks a short person's knees into the floor).
    for &e in &people {
        set(&mut app, e, "pray", 1.0);
    }
    run(&mut app, 4.0);
    let stock = bone(&app, people[1], "hips").y;
    for (&k, &e) in builds.iter().zip(&people) {
        let hips = bone(&app, e, "hips");
        eprintln!("pray build {k}: hips {hips}, stock {stock}");
        assert!(
            (hips.y - stock * k).abs() < 0.05,
            "kneeling, a build of {k}: the hips at {hips}, the stock person's at {stock}"
        );
    }
}
