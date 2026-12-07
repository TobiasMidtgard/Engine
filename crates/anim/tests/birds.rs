//! Birds on request (for the NPC module's wildlife): a gull, a grey heron, a raven (rook,
//! crow), a mallard, a golden eagle, a griffon vulture or a red grouse, each on its own
//! winged skeleton, sized by the request's length; the NPC module moves them and tells the
//! body what they do with the `fly`, `glide`, `hover`, `swim` and `peck` parameters and the
//! `take_off` and `land` triggers.

use engine_anim::build::bird::{self, Bird};
use engine_anim::{AnimationPlugin, Animator, AnimatorSettings, Body, BodyKind};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationEvent, AnimationParams, BodyRequest, SkeletonPose};

const STEP: f64 = 1.0 / 60.0;

#[derive(Resource, Default)]
struct Heard(Vec<String>);

fn listen(mut heard: ResMut<Heard>, mut events: MessageReader<AnimationEvent>) {
    heard.0.extend(events.read().map(|e| e.name.clone()));
}

fn app() -> App {
    let mut app = App::new();
    app.world.resource_mut::<EngineConfig>().headless = true;
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual { step_secs: STEP });
    app.add_plugins((WorldPlugin, AnimationPlugin));
    app.world.init_resource::<Heard>();
    app.add_systems(Last, listen);
    app
}

fn spawn(app: &mut App, request: BodyRequest, x: f64) -> Entity {
    let t = Transform::from_translation(DVec3::new(x, 0.0, 0.0));
    app.world
        .spawn((
            t,
            GlobalTransform::from(t),
            request,
            AnimationParams::default(),
        ))
        .id()
}

fn run(app: &mut App, secs: f64) {
    for _ in 0..(secs / STEP) as usize {
        app.update();
    }
}

fn set(app: &mut App, e: Entity, name: &str, value: f32) {
    app.world
        .get_mut::<AnimationParams>(e)
        .unwrap()
        .set(name, value);
}

fn in_state(app: &App, e: Entity, state: &str) -> bool {
    app.world
        .get::<Animator>(e)
        .and_then(|a| a.graph())
        .is_some_and(|g| g.in_state(state))
}

fn bone(app: &App, e: Entity, name: &str) -> Vec3 {
    let p = app.world.get::<SkeletonPose>(e).expect("a pose");
    p.bones[p.index_of(name).expect(name)].translation
}

#[test]
fn every_bird_kind_and_alias_gets_a_winged_body_of_its_size() {
    let mut app = app();
    let asked = [
        ("gull", None, "gull"),
        ("herring_gull", None, "gull@60cm"),
        ("grey_heron", None, "heron"),
        ("rook", None, "raven@47cm"),
        ("raven", Some(0.6), "raven@60cm"),
        ("mallard", None, "mallard"),
        ("golden_eagle", None, "eagle"),
        ("griffon_vulture", None, "vulture"),
        ("red_grouse", None, "grouse"),
    ];
    let birds: Vec<Entity> = asked
        .iter()
        .enumerate()
        .map(|(i, (kind, length, _))| {
            let mut r = BodyRequest::new(*kind).with_seed(i as u64);
            r.height = *length;
            spawn(&mut app, r, 3.0 * i as f64)
        })
        .collect();
    run(&mut app, 0.3);
    for (&e, (kind, _, skeleton)) in birds.iter().zip(asked) {
        let w = &app.world;
        let want = Bird::of_kind(kind).unwrap();
        assert_eq!(w.get::<Body>(e).map(|b| b.kind), Some(BodyKind::Bird(want)));
        assert_eq!(
            w.get::<AnimatorSettings>(e).map(|s| s.skeleton.as_str()),
            Some(skeleton)
        );
        assert!(
            w.get::<engine_anim::SkinnedMeshRenderer>(e).is_some(),
            "{kind}: drawn"
        );
        assert!(in_state(&app, e, "ground"), "{kind}: standing");
    }
    // Standing heights: the heron tall on its legs, the grouse low.
    let head = |i: usize| bone(&app, birds[i], "head").y;
    assert!((0.7..1.0).contains(&head(2)), "heron's head at {}", head(2));
    assert!(head(8) < 0.3, "grouse's head at {}", head(8));
    assert!(head(4) > head(3), "a 60 cm raven stands taller than a rook");
}

#[test]
fn a_gull_takes_off_flies_glides_hovers_and_lands_with_events_at_lift_off_and_touch_down() {
    let mut app = app();
    let gull = spawn(&mut app, BodyRequest::new("gull").with_seed(1), 0.0);
    run(&mut app, 0.5);
    set(&mut app, gull, bird::FLY, 1.0);
    run(&mut app, 0.1);
    assert!(in_state(&app, gull, "take_off"));
    run(&mut app, bird::take_off_secs(Bird::Gull, 1.0) as f64 + 0.3);
    assert!(in_state(&app, gull, "fly"), "flapping after the take-off");
    assert!(
        app.world
            .resource::<Heard>()
            .0
            .iter()
            .any(|n| n == "lift_off")
    );
    // Flapping, the wings sweep up and down; gliding, they hold still.
    let tip_travel = |app: &mut App, secs: f64| {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for _ in 0..(secs / STEP) as usize {
            app.update();
            let y = bone(app, gull, "wing_tip_r").y - bone(app, gull, "body").y;
            lo = lo.min(y);
            hi = hi.max(y);
        }
        hi - lo
    };
    let flapping = tip_travel(&mut app, 1.0);
    set(&mut app, gull, bird::GLIDE, 1.0);
    run(&mut app, 0.6);
    let gliding = tip_travel(&mut app, 1.0);
    assert!(flapping > 0.25, "the tips beat through {flapping} m");
    assert!(gliding < 0.3 * flapping, "held out gliding: {gliding} m");
    // The wings spread wide in the air.
    let span = bone(&app, gull, "wing_tip_r").distance(bone(&app, gull, "wing_tip_l"));
    assert!(span > 0.6, "wings spread {span} m");
    set(&mut app, gull, bird::HOVER, 1.0);
    run(&mut app, 0.5);
    assert!(in_state(&app, gull, "hover"));
    set(&mut app, gull, bird::HOVER, 0.0);
    set(&mut app, gull, bird::FLY, 0.0);
    run(&mut app, 0.2);
    assert!(in_state(&app, gull, "land"));
    run(&mut app, bird::land_secs(Bird::Gull, 1.0) as f64 + 0.5);
    assert!(in_state(&app, gull, "ground"), "standing after the landing");
    assert!(
        app.world
            .resource::<Heard>()
            .0
            .iter()
            .any(|n| n == "touch_down")
    );
    // Folded again: the wingtips back along the body.
    let span = bone(&app, gull, "wing_tip_r").distance(bone(&app, gull, "wing_tip_l"));
    assert!(span < 0.2, "wings folded to {span} m");
}

#[test]
fn a_mallard_swims_and_dabbles_and_a_raven_pecks() {
    let mut app = app();
    let duck = spawn(&mut app, BodyRequest::new("mallard").with_seed(2), 0.0);
    let raven = spawn(&mut app, BodyRequest::new("raven").with_seed(3), 3.0);
    run(&mut app, 0.5);
    let standing = bone(&app, duck, "body").y;
    let bill_up = bone(&app, raven, "bill").y;
    set(&mut app, duck, bird::SWIM, 1.0);
    set(&mut app, raven, bird::PECK, 1.0);
    run(&mut app, 1.0);
    assert!(in_state(&app, duck, "swim"));
    assert!(in_state(&app, raven, "peck"));
    // Afloat, the body rides low on the waterline at the entity's origin.
    let floating = bone(&app, duck, "body").y;
    assert!(
        floating < 0.5 * standing,
        "afloat at {floating} from {standing}"
    );
    set(&mut app, duck, bird::PECK, 1.0);
    run(&mut app, 1.0);
    assert!(in_state(&app, duck, "dabble"));
    // Pecking, the raven's bill (its root's joint) goes down near the ground.
    let mut lowest = f32::MAX;
    for _ in 0..120 {
        app.update();
        lowest = lowest.min(bone(&app, raven, "bill").y);
    }
    assert!(
        lowest < 0.4 * bill_up,
        "the bill reaches {lowest} m from {bill_up}"
    );
}
