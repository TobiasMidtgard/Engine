//! Villagers at work on NPC AI's word: `cook`, `chop`, `serve`, `sell` and `watch` up take a
//! person from standing into its loop with the tool in hand (ladle, knife, tankard, staff) and
//! back out when it drops; `pray` kneels, stays down with the hands together and gets up again.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{
    CHOP, CHOPPING, COOK, COOKING, PRAY, PRAYING, SELL, SELLING, SERVE, SERVING, WATCH, WATCHING,
};
use engine_anim::tools::{Tool, WorkTool};
use engine_core::prelude::*;
use engine_core::time::TimeSource;
use engine_world::WorldPlugin;
use engine_world::animation::{AnimationEvent, AnimationParams, BodyRequest, SkeletonPose};

const STEP: f64 = 1.0 / 60.0;

#[derive(Resource, Default)]
struct Heard(Vec<(Entity, String)>);

fn listen(mut heard: ResMut<Heard>, mut events: MessageReader<AnimationEvent>) {
    for e in events.read() {
        heard.0.push((e.entity, e.name.clone()));
    }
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

fn person(app: &mut App, seed: u64) -> Entity {
    let t = Transform::default();
    app.world
        .spawn((
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(seed),
            AnimationParams::default(),
        ))
        .id()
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

fn state(app: &App, e: Entity) -> String {
    let a = app.world.get::<engine_anim::animator::Animator>(e).unwrap();
    a.graph()
        .map(|g| g.active_states())
        .unwrap_or_default()
        .first()
        .cloned()
        .unwrap_or_default()
}

fn tool(app: &App, e: Entity) -> Option<Tool> {
    app.world.get::<WorkTool>(e).and_then(|w| w.tool)
}

#[test]
fn each_trade_starts_with_its_tool_and_stops_when_its_parameter_drops() {
    let mut app = app();
    let trades = [
        (COOK, COOKING, Some(Tool::Ladle)),
        (CHOP, CHOPPING, Some(Tool::Knife)),
        (SERVE, SERVING, Some(Tool::Tankard)),
        (SELL, SELLING, None),
        (WATCH, WATCHING, Some(Tool::Staff)),
    ];
    let people: Vec<Entity> = (0..trades.len())
        .map(|i| person(&mut app, 30 + i as u64))
        .collect();
    run(&mut app, 0.8);
    for (&p, (param, _, _)) in people.iter().zip(&trades) {
        set(&mut app, p, param, 1.0);
    }
    run(&mut app, 1.5);
    for (&p, (_, st, t)) in people.iter().zip(&trades) {
        assert_eq!(state(&app, p), *st);
        assert_eq!(tool(&app, p), *t, "{st}");
    }
    let chopper = people[1];
    assert!(
        app.world
            .resource::<Heard>()
            .0
            .iter()
            .any(|(who, n)| *who == chopper && n == "chop"),
        "the knife comes down"
    );
    for (&p, (param, _, _)) in people.iter().zip(&trades) {
        set(&mut app, p, param, 0.0);
    }
    run(&mut app, 1.2);
    for (&p, (_, st, _)) in people.iter().zip(&trades) {
        assert_eq!(state(&app, p), "move", "out of {st}");
        assert_eq!(tool(&app, p), None, "put away after {st}");
    }
}

#[test]
fn a_priest_kneels_prays_and_gets_up() {
    let mut app = app();
    let p = person(&mut app, 40);
    run(&mut app, 0.8);
    let standing = bone(&app, p, "hips");
    set(&mut app, p, PRAY, 1.0);
    run(&mut app, 3.0);
    assert_eq!(state(&app, p), PRAYING);
    let (hips, head) = (bone(&app, p, "hips"), bone(&app, p, "head"));
    assert!(hips.y < standing.y - 0.3, "kneeling: {hips} vs {standing}");
    let (l, r) = (bone(&app, p, "hand_l"), bone(&app, p, "hand_r"));
    assert!(l.distance(r) < 0.12, "hands together: {l} {r}");
    assert!(r.y < head.y && r.y > hips.y, "at the chest: {r}");
    set(&mut app, p, PRAY, 0.0);
    run(&mut app, 3.0);
    assert_eq!(state(&app, p), "move");
    assert!(bone(&app, p, "hips").y > standing.y - 0.08, "up again");
}
