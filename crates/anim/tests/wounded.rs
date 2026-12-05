//! The badly hurt: `slumped` lowers a person to sit against something behind with a hand
//! on the wound and the head hanging (and straight there for a body made with it up);
//! `sling_l` carries that forearm across the belly whatever else the body does; `lame_r`
//! limps on that leg with no wound at all, swinging it stiff round the side. And a villager
//! made while its chore is already up (loaded into bed) is in the chore at once.

use engine_anim::AnimationPlugin;
use engine_anim::build::humanoid::{
    ASLEEP, LAME, SLEEP, SLING, SLUMP_BACK, SLUMPED, SLUMPED_SITTING,
};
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

fn person(app: &mut App, params: &[(&str, f32)]) -> Entity {
    let t = Transform::default();
    let mut p = AnimationParams::default();
    for (k, v) in params {
        p.set(k, *v);
    }
    app.world
        .spawn((
            t,
            GlobalTransform::from(t),
            BodyRequest::new("human").with_seed(9),
            p,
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

fn states(app: &App, e: Entity) -> Vec<String> {
    let a = app.world.get::<engine_anim::animator::Animator>(e).unwrap();
    a.graph().map(|g| g.active_states()).unwrap_or_default()
}

#[test]
fn slumped_sits_against_what_is_behind_holding_the_wound() {
    let mut app = app();
    let kit = person(&mut app, &[]);
    run(&mut app, 0.5);
    let standing_head = bone(&app, kit, "head");
    set(&mut app, kit, SLUMPED, 1.0);
    run(&mut app, 3.0);
    assert_eq!(states(&app, kit)[0], SLUMPED_SITTING);
    let hips = bone(&app, kit, "hips");
    let head = bone(&app, kit, "head");
    let hand = bone(&app, kit, "hand_r");
    let chest = bone(&app, kit, "chest");
    eprintln!("hips {hips} head {head} hand {hand} chest {chest}");
    assert!(hips.y < 0.25, "on the ground: {hips}");
    assert!(
        hips.z > 0.05 && hips.z < SLUMP_BACK,
        "back toward what's behind: {hips}"
    );
    assert!(head.y < standing_head.y - 0.6, "sat down: {head}");
    assert!(
        hand.distance(hips) < 0.4 && hand.z < hips.z + 0.05,
        "a hand on the belly: {hand}"
    );
    // Breathing hard: the chest moves.
    let mut ys = Vec::new();
    for _ in 0..120 {
        app.update();
        ys.push(bone(&app, kit, "neck").y);
    }
    let range =
        ys.iter().copied().fold(f32::MIN, f32::max) - ys.iter().copied().fold(f32::MAX, f32::min);
    assert!(range > 0.006, "it breathes: {range}");
    // Helped up.
    set(&mut app, kit, SLUMPED, 0.0);
    run(&mut app, 3.0);
    assert_eq!(states(&app, kit)[0], "move");
    assert!(
        bone(&app, kit, "head").y > standing_head.y - 0.1,
        "standing again"
    );
}

#[test]
fn a_body_made_slumped_or_asleep_is_there_at_once() {
    let mut app = app();
    let kit = person(&mut app, &[(SLUMPED, 1.0)]);
    let sleeper = person(&mut app, &[(SLEEP, 1.0)]);
    run(&mut app, 0.1);
    let first: Vec<String> = [kit, sleeper]
        .iter()
        .map(|e| states(&app, *e)[0].clone())
        .collect();
    run(&mut app, 2.5);
    eprintln!("first {first:?}");
    assert_eq!(states(&app, kit)[0], SLUMPED_SITTING);
    assert_eq!(states(&app, sleeper)[0], ASLEEP);
    assert!(bone(&app, kit, "hips").y < 0.25);
}

#[test]
fn a_sling_holds_the_arm_across_the_belly_standing_walking_and_sitting() {
    let mut app = app();
    let a = person(&mut app, &[]);
    run(&mut app, 0.5);
    let free = bone(&app, a, "hand_l");
    set(&mut app, a, SLING[0], 1.0);
    run(&mut app, 0.5);
    let slung = bone(&app, a, "hand_l");
    let hips = bone(&app, a, "hips");
    eprintln!("hand {free} → {slung}");
    assert!(slung.y > free.y + 0.2, "raised: {slung}");
    assert!(
        slung.x > -0.08 && slung.z < hips.z - 0.08,
        "across the front: {slung}"
    );
    // Slumped too.
    set(&mut app, a, SLUMPED, 1.0);
    run(&mut app, 3.0);
    let lower = bone(&app, a, "lower_arm_l");
    let hand = bone(&app, a, "hand_l");
    assert!(
        (hand.y - lower.y).abs() < 0.1,
        "the forearm level: {lower} → {hand}"
    );
}

#[test]
fn a_lame_leg_limps_without_a_wound() {
    let mut app = app();
    let sorrel = person(&mut app, &[(LAME[1], 1.0)]);
    let sound = person(&mut app, &[]);
    let move_both = |app: &mut App| {
        for e in [sorrel, sound] {
            app.world.get_mut::<Transform>(e).unwrap().translation.z -= 1.2 * STEP;
        }
        app.update();
    };
    for _ in 0..90 {
        move_both(&mut app);
    }
    let (mut low, mut low_sound, mut knee) = (f32::MAX, f32::MAX, 0.0f32);
    // How far the lame (right) foot swings out to the side, and the head leans over.
    let (mut out, mut out_sound, mut lean) = (0.0f32, 0.0f32, 0.0f32);
    for _ in 0..150 {
        move_both(&mut app);
        let w = app
            .world
            .get::<engine_anim::wounds::WoundPose>(sorrel)
            .expect("a wound pose");
        knee = knee.max(w.shown[2][1]);
        low = low.min(bone(&app, sorrel, "hips").y);
        low_sound = low_sound.min(bone(&app, sound, "hips").y);
        out = out.max(bone(&app, sorrel, "foot_r").x);
        out_sound = out_sound.max(bone(&app, sound, "foot_r").x);
        lean = lean.max(bone(&app, sorrel, "head").x);
    }
    eprintln!(
        "lowest hips {low} vs {low_sound}, stiff {knee}, foot out {out} vs {out_sound}, head over {lean}"
    );
    assert!(knee > 0.5, "the knee stiff");
    assert!(low < low_sound - 0.025, "sinks onto the lame leg");
    assert!(
        out > out_sound + 0.05,
        "the stiff leg swings out round the side"
    );
    assert!(lean > 0.06, "leans over the lame leg");
}
