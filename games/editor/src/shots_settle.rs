//! Pictures of whole places put down in one click (`--script kit_settle`): a hamlet, a
//! village, a walled town and a castle on the hills about a landscape's middle, first as the
//! ghost under the cursor, then built, from the air, from the road and from among the houses.

use std::path::PathBuf;

use engine::prelude::*;

use crate::editor::{Editor, Tool};
use crate::shots::{ShotScript, Step};
use crate::shots_kit::{hold_hour, viewport_only};
use crate::town_settle::{self, Kind};

/// The places: what kind, size and dice. Where each stands is looked for ([`seek`]).
const SITES: Sites = [
    (Kind::Village, 1, 1),
    (Kind::Castle, 1, 1),
    (Kind::Town, 1, 1),
    (Kind::Hamlet, 1, 1),
];

/// The same for `kit_places`: a farm on the slope, a camp on the rise, an abbey on the flat,
/// and a few travellers.
const PLACES: Sites = [
    (Kind::Farmstead, 1, 1),
    (Kind::Camp, 1, 1),
    (Kind::Abbey, 1, 1),
    (Kind::Camp, 0, 1),
];

type Sites = [(Kind, usize, u32); 4];

/// Where the places stand, and which way they face (quarter turns).
#[derive(Resource, Debug, Clone, Copy, Default)]
struct Found {
    /// One spot for each of [`SITES`] (the [`ROADS`] take the last), then the [`HANDS`]'.
    at: [[f64; 2]; 5],
    turns: u8,
}

/// Looks the land over for a good spot for each place, as anybody would before building: the
/// town on the flattest ground, the castle on a rise, the village and the hamlet on a gentle
/// slope, all with the evening sun on their fronts and no mountain in its way.
fn seek(world: &mut World, places: &Sites) {
    let sun = world
        .get_resource::<engine::world::WeatherState>()
        .map_or(Vec3::new(-1.0, 0.4, 0.0), |w| w.sun_direction);
    let toward = f64::from(sun.x).atan2(f64::from(sun.z));
    let rise = f64::from(sun.y) / f64::from(sun.x.hypot(sun.z)).max(0.05);
    let h = |x: f64, z: f64| ground(world, x, z).y;
    // The highest, the lowest and the mean height round a spot, out to `r`.
    let round = |x: f64, z: f64, r: f64| {
        let (mut low, mut high, mut sum) = (f64::MAX, f64::MIN, 0.0);
        for k in 0..24 {
            let a = k as f64 * std::f64::consts::TAU / 12.0;
            let r = if k < 12 { r } else { r * 0.5 };
            let y = h(x + a.sin() * r, z + a.cos() * r);
            (low, high, sum) = (low.min(y), high.max(y), sum + y);
        }
        (low, high, sum / 24.0)
    };
    let mut found = Found {
        at: [[0.0; 2]; 5],
        turns: ((toward / std::f64::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as u8,
    };
    let reach = [80.0, 60.0, 110.0, 55.0];
    let mut taken: Vec<usize> = Vec::new();
    for k in [2usize, 0, 1, 3] {
        let mut best = f64::MAX;
        for (i, j) in (-14..=14).flat_map(|i| (-14..=14).map(move |j| (i, j))) {
            let (x, z) = (i as f64 * 60.0, j as f64 * 60.0);
            let near = taken.iter().any(|&t| {
                let [u, w] = found.at[t];
                (x - u).hypot(z - w) < reach[t] + reach[k] + 90.0
            });
            if near {
                continue;
            }
            let here = h(x, z);
            let shade = (1..=20)
                .map(|n| {
                    let r = n as f64 * 90.0;
                    (h(x + toward.sin() * r, z + toward.cos() * r) - here) / r
                })
                .fold(0.0f64, f64::max);
            let (low, high, _) = round(x, z, reach[k]);
            let fall = high - low;
            let score = match k {
                // A rise: the ground falls away on all sides, and is even on top.
                1 => {
                    let (a, b, _) = round(x, z, 32.0);
                    let (_, _, foot) = round(x, z, 110.0);
                    (b - a) * 1.2 + (9.0 - (here - foot)).abs()
                }
                2 => fall,
                _ => (fall - 5.0).abs(),
            } + 60.0 * (shade - rise * 0.45).max(0.0)
                + x.hypot(z) * 0.002;
            if score < best {
                best = score;
                found.at[k] = [x, z];
            }
        }
        let [x, z] = found.at[k];
        let (low, high, _) = round(x, z, reach[k]);
        engine::core::log::info!(
            "settle: {:?} at {x:.0} {z:.0}, {:.1} m of fall, score {best:.1}",
            places[k].0,
            high - low
        );
        taken.push(k);
    }
    world.insert_resource(found);
}

/// A view of a place, about its middle: the eye's bearing from the way it faces (degrees),
/// how far out and how high over the ground there; the same for what it looks at; the lens.
struct View {
    site: usize,
    eye: [f64; 3],
    to: [f64; 3],
    lens: f32,
    name: &'static str,
}

const fn view(site: usize, eye: [f64; 3], to: [f64; 3], lens: f32, name: &'static str) -> View {
    View {
        site,
        eye,
        to,
        lens,
        name,
    }
}

/// `n` in this place's script variables, or `default`.
fn number(name: &str, default: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

fn ground(world: &World, x: f64, z: f64) -> DVec3 {
    let y = world
        .get_resource::<engine::world::Ground>()
        .and_then(|g| g.height(DVec3::new(x, 200.0, z)))
        .unwrap_or_default();
    DVec3::new(x, y, z)
}

/// The point `at` (bearing, meters out, meters up) of site `k` stands for.
fn spot(world: &World, k: usize, at: [f64; 3]) -> DVec3 {
    let Found { at: sites, turns } = world.get_resource().copied().unwrap_or_default();
    let [x, z] = sites[if k == HANDS { ROADS } else { k.min(ROADS - 1) }];
    let a = turns as f64 * std::f64::consts::FRAC_PI_2 + at[0].to_radians();
    let p = ground(world, x + a.sin() * at[1], z + a.cos() * at[1]);
    p + DVec3::Y * at[2]
}

/// Logs the lie of the land: heights out along sixteen bearings (`SETTLE_SURVEY` set).
fn survey(world: &World) {
    if std::env::var("SETTLE_SURVEY").is_err() {
        return;
    }
    for k in 0..16 {
        let a = k as f64 * std::f64::consts::TAU / 16.0;
        let heights: Vec<String> = [60, 120, 200, 300, 450, 600, 800, 1100, 1500, 1900]
            .iter()
            .map(|r| {
                let r = *r as f64;
                format!("{r:.0}:{:.0}", ground(world, a.sin() * r, a.cos() * r).y)
            })
            .collect();
        engine::core::log::info!(
            "settle: bearing {:.0}: {}",
            a.to_degrees(),
            heights.join(" ")
        );
    }
}

fn look(world: &mut World, editor: &mut Editor, v: &View) {
    let (eye, to) = (spot(world, v.site, v.eye), spot(world, v.site, v.to));
    aim(world, editor, eye, to, v.lens);
}

fn aim(world: &mut World, editor: &mut Editor, eye: DVec3, to: DVec3, lens: f32) {
    if let Some(mut t) = world.get_mut::<Transform>(editor.camera) {
        *t = Transform::from_translation(eye).looking_at(to, Vec3::Y);
        let forward = t.forward();
        if let Some(mut c) = world.get_mut::<crate::camera::EditorCamera>(editor.camera) {
            *c = crate::camera::EditorCamera::looking(forward);
        }
    }
    if let Some(mut c) = world.get_mut::<Camera>(editor.camera) {
        c.projection = Projection::Perspective {
            fov_y_deg: lens,
            near: 0.1,
        };
    }
}

/// In the walk of the abbey's cloister, along its columns; or in the churchyard, the high
/// cross before the church.
fn look_at_the_abbey(world: &mut World, editor: &mut Editor, yard: bool) {
    let key = if yard { "high_cross" } else { "cloister" };
    let mut all = world.query::<(&engine_kit::KitPiece, &GlobalTransform)>();
    let mut find = |key: &str| {
        let mut found = all.iter(world).filter(|(p, _)| p.piece == key);
        found.next().map(|(p, t)| (p.size().x as f64, *t))
    };
    let (Some((wide, at)), Some((_, walk))) = (find(key), find("cloister")) else {
        return;
    };
    let (mid, turn) = (at.translation(), at.rotation().as_dquat());
    let (eye, to) = if yard {
        // From the yard's far corner: the graves, the cross, the church behind.
        let church = (walk.translation() - mid).with_y(0.0).normalize_or_zero();
        let along = DVec3::new(church.z, 0.0, -church.x);
        (
            mid - church * 6.6 + along * 8.4 + DVec3::Y * 1.7,
            mid + church * 7.0 - along * 1.5 + DVec3::Y * 3.4,
        )
    } else {
        // Down one side of the walk, the garth to one hand.
        let edge = wide * 0.5 - 1.9;
        (
            mid + turn * DVec3::new(edge - 0.4, 1.75, edge - 0.6),
            mid + turn * DVec3::new(edge - 1.9, 1.7, -edge),
        )
    };
    aim(world, editor, eye, to, 66.0);
}

/// Before a house with a hedge and flowers along its wall, the sun on it: from its road
/// (`near` false) or from inside its garden.
fn look_at_a_garden(world: &mut World, editor: &mut Editor, near: bool) {
    let sun = world
        .get_resource::<engine::world::WeatherState>()
        .map_or(Vec3::Z, |w| w.sun_direction);
    let mid = spot(world, 0, [0.0; 3]);
    let mut all = world.query::<(&engine_kit::KitPiece, &GlobalTransform)>();
    let (mut beds, mut hedges, mut flights) = (Vec::new(), Vec::new(), Vec::new());
    for (p, at) in all.iter(world) {
        match p.piece.as_str() {
            "flower_border" if p.size().y < 1.2 => {
                beds.push((at.translation(), at.rotation() * Vec3::Z));
            }
            "hedge" => hedges.push(at.translation()),
            "door_steps" => flights.push(at.translation()),
            _ => {}
        }
    }
    let score = |(p, out): &(DVec3, Vec3)| {
        let within = |list: &[DVec3], r: f64| list.iter().filter(|h| h.distance(*p) < r).count();
        let steps = if near {
            within(&flights, 5.0) as f64 * 4.0
        } else {
            0.0
        };
        out.dot(sun) as f64 * 6.0 + within(&hedges, 7.0).min(5) as f64
            - steps
            - p.distance(mid) * 0.03
    };
    let Some(&(p, out)) = beds.iter().max_by(|a, b| score(a).total_cmp(&score(b))) else {
        return;
    };
    let out = out.as_dvec3();
    let side = DVec3::Y.cross(out);
    let (far, off, up, lens) = if near {
        (2.4, 2.8, 1.3, 50.0)
    } else {
        (10.0, 5.0, 2.0, 50.0)
    };
    let eye = p + out * far + side * off;
    let eye = ground(world, eye.x, eye.z) + DVec3::Y * up;
    let to = p + out * 0.3 + DVec3::Y * if near { 0.7 } else { 1.7 };
    aim(world, editor, eye, to, lens);
}

/// Stands on the village's roads where the most doors are ahead, on both sides, and looks
/// down the street from there.
fn look_down_the_street(
    world: &mut World,
    editor: &mut Editor,
    site: usize,
    wide: std::ops::Range<f32>,
) {
    let mid = spot(world, site, [0.0; 3]);
    let mut all = world.query::<(&engine_kit::KitPiece, &GlobalTransform)>();
    let doors: Vec<DVec3> = all
        .iter(world)
        .filter(|(p, at)| {
            matches!(p.piece.as_str(), "door" | "house") && at.translation().distance(mid) < 90.0
        })
        .map(|(_, at)| at.translation())
        .collect();
    let mut roads = world.query::<(&engine_kit::KitRoad, &GlobalTransform)>();
    let mut best = (0.0, DVec3::ZERO, DVec3::ZERO);
    for (road, at) in roads.iter(world) {
        let rows: Vec<DVec3> = road
            .rows
            .iter()
            .map(|r| at.translation() + DVec3::new(r[0].into(), 0.0, r[1].into()))
            .collect();
        for (i, j) in (0..rows.len()).flat_map(|i| (0..rows.len()).map(move |j| (i, j))) {
            let ahead = rows[j] - rows[i];
            let long = ahead.length();
            if !(16.0..26.0).contains(&long) || !wide.contains(&road.width) {
                continue;
            }
            let ahead = ahead / long;
            let mut sides = [0.0f64; 2];
            for d in &doors {
                let to = (*d - rows[i]) * DVec3::new(1.0, 0.0, 1.0);
                let (far, off) = (to.dot(ahead), to.cross(ahead).y);
                if (6.0..45.0).contains(&far) && off.abs() < 4.0 + far * 0.6 {
                    sides[usize::from(off > 0.0)] += 1.0 / (1.0 + far * 0.03);
                }
            }
            let score = sides[0].min(sides[1]) * 2.0 + sides[0].max(sides[1]);
            if score > best.0 {
                best = (score, rows[i], rows[j]);
            }
        }
    }
    let (_, from, to) = best;
    let eye = ground(world, from.x, from.z) + DVec3::Y * 1.9;
    let to = ground(world, to.x, to.z) + DVec3::Y * 2.6;
    aim(world, editor, eye, to, 58.0);
}

/// The people of a place live there for `seconds` until `hour` of a market day, as after Play
/// (two seconds a frame), and then stand still for
/// their pictures.
fn let_them_live(steps: &mut Vec<Step>, hour: f32, seconds: u32) {
    use engine::core::time::TimeSource;
    const FRAME_S: f64 = 2.0;
    steps.push(Step::Do(Box::new(move |world, editor| {
        // (Up at the sky, which is quick to draw.)
        let from = view(0, [0.0, 10.0, 40.0], [0.0, 12.0, 90.0], 30.0, "");
        look(world, editor, &from);
        crate::editor::play(world, editor);
        let n = crate::town_folk::move_in(world);
        engine::core::log::info!("settle: {n} people moved in");
        let day = engine_npc::trades::MARKET_DAY as u64;
        world.insert_resource(engine::world::GameClock {
            timescale: 1.0,
            ..engine::world::GameClock::at(day, f64::from(hour) - f64::from(seconds) / 3600.0)
        });
        world.insert_resource(engine::world::SimulationRange {
            active_m: 260.0,
            ..Default::default()
        });
        let mut time = world.resource_mut::<Time>();
        time.resume();
        time.set_source(TimeSource::Manual { step_secs: FRAME_S });
        time.set_max_delta(FRAME_S);
        let mut fixed = world.resource_mut::<FixedTime>();
        let hz = fixed.hz();
        fixed.set_max_steps((FRAME_S * hz) as u32);
    })));
    steps.push(Step::Wait((f64::from(seconds) / FRAME_S) as u32));
    steps.push(Step::Do(Box::new(|world, editor| {
        editor.mode = crate::editor::Mode::Edit;
        editor.play = None;
        let mut time = world.resource_mut::<Time>();
        time.set_source(TimeSource::Realtime);
        time.set_max_delta(0.25);
        time.pause();
        world.resource_mut::<FixedTime>().set_max_steps(8);
        let mut folk = world.query::<(&Name, &Transform, &engine_npc::days::Resident)>();
        for (name, t, r) in folk.iter(world) {
            let p = t.translation;
            engine::core::log::info!("settle: {name}, {} at {p:.1?}", r.id);
        }
    })));
}

/// Looks at the most people who are out of doors together, from where nothing hides them;
/// `k` 1 for the next such place.
fn look_at_people(world: &mut World, editor: &mut Editor, k: usize) {
    let mid = spot(world, 0, [0.0; 3]);
    let mut rooms = world.query::<(&engine::world::Room, &GlobalTransform)>();
    let rooms: Vec<(DVec3, Quat, engine::world::RoomBox)> = rooms
        .iter(world)
        .filter(|(r, _)| r.indoor)
        .flat_map(|(r, at)| {
            let at = (at.translation(), at.rotation());
            r.boxes.iter().map(move |b| (at.0, at.1, *b))
        })
        .collect();
    let indoors = |p: DVec3| {
        rooms.iter().any(|(at, turn, b)| {
            let l = turn.inverse() * (p - *at).as_vec3() - b.center;
            l.abs().cmple(b.half_extents + 0.3).all()
        })
    };
    let mut folk = world.query_filtered::<&Transform, With<engine_npc::days::Resident>>();
    let mut out: Vec<DVec3> = folk
        .iter(world)
        .map(|t| t.translation)
        .filter(|p| p.distance(mid) < 160.0)
        .filter(|p| !indoors(*p))
        .collect();
    let crowd = |all: &[DVec3], p: DVec3| all.iter().filter(|q| q.distance(p) < 8.0).count();
    let mut at = None;
    for _ in 0..=k {
        at = out.iter().copied().max_by_key(|p| crowd(&out, *p));
        let Some(p) = at else { return };
        out.retain(|q| q.distance(p) > 16.0);
    }
    let Some(p) = at else { return };
    let sun = world
        .get_resource::<engine::world::WeatherState>()
        .map_or(Vec3::Z, |w| w.sun_direction)
        .as_dvec3();
    let best = (0..10)
        .map(|i| {
            let a = i as f64 * std::f64::consts::TAU / 10.0;
            let way = DVec3::new(a.sin(), 0.0, a.cos());
            let eye = p + way * 8.0;
            let eye = ground(world, eye.x, eye.z) + DVec3::Y * 2.0;
            let to = p + DVec3::Y * 1.2;
            let far = eye.distance(to);
            let dir = ((to - eye) / far).as_vec3();
            let clear = crate::picking::pick_surface(world, eye, dir, far, &|_| false)
                .map_or(far, |hit| hit.distance(eye));
            (clear / far + 0.25 * way.dot(sun), eye, to)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, eye, to)) = best {
        aim(world, editor, eye, to, 50.0);
    }
}

/// The roads by themselves, on the slope the hamlet would have: a street, a track that joins
/// it, a path that leaves it and a stream below them.
const ROADS: usize = SITES.len();

/// `x` to the right of the way a place faces and `z` out that way, `up` over the ground,
/// as [`spot`] takes them.
fn aside(x: f64, z: f64, up: f64) -> [f64; 3] {
    [x.atan2(z).to_degrees(), x.hypot(z), up]
}

/// Single houses put down by hand on a hillside.
const HANDS: usize = ROADS + 1;

/// A steep place that faces the sun, in reach of the hamlet and clear of every other place.
fn seek_steep(world: &mut World) {
    let Found { at, turns } = world.get_resource().copied().unwrap_or_default();
    let [x0, z0] = at[ROADS - 1];
    let a = turns as f64 * std::f64::consts::FRAC_PI_2;
    let (out, side) = (DVec2::new(a.sin(), a.cos()), DVec2::new(a.cos(), -a.sin()));
    let h = |p: DVec2| ground(world, p.x, p.y).y;
    let mut best = (f64::MAX, [x0, z0]);
    for (i, j) in (-20..=20).flat_map(|i| (-20..=20).map(move |j| (i, j))) {
        let p = DVec2::new(x0 + i as f64 * 20.0, z0 + j as f64 * 20.0);
        if at[..ROADS]
            .iter()
            .any(|s| p.distance(DVec2::from(*s)) < 130.0)
        {
            continue;
        }
        // It falls by a storey under each house, and little from one house to the next.
        let falls = |q: DVec2| h(q - out * 5.0) - h(q + out * 5.0);
        let three = [-21.0, 0.0, 21.0].map(|u| p + side * u);
        let uneven: f64 = three.iter().map(|q| (falls(*q) - 2.4).abs()).sum();
        let score = uneven
            + (h(three[0]) - h(three[2])).abs() * 0.4
            + p.distance(DVec2::new(x0, z0)) * 0.002;
        if score < best.0 {
            best = (score, [p.x, p.y]);
        }
    }
    engine::core::log::info!("settle: a hillside at {:.0?}, score {:.1}", best.1, best.0);
    if let Some(mut found) = world.get_resource_mut::<Found>() {
        found.at[ROADS] = best.1;
    }
}

/// An inn, a house and a chapel, each with one click. (`SETTLE_SEAT=off`: as they stood before
/// the tool looked at the ground under them.)
fn by_hand(world: &mut World, editor: &mut Editor) {
    use engine_kit::{Cover, KitPiece, Style};
    let turns = world.get_resource::<Found>().map_or(0, |f| f.turns);
    let houses = [
        ("inn", [3, 2, 2], Style::Timber, Cover::Clay, 21.0),
        ("house", [2, 2, 2], Style::Stone, Cover::Slate, 0.0),
        ("cottage", [3, 2, 1], Style::Timber, Cover::Thatch, -20.0),
    ];
    for (key, size, style, cover, x) in houses {
        let at = spot(world, HANDS, aside(x, 0.0, 0.0));
        let cover = Some(cover);
        let b = crate::shots_kit::stamp(world, editor, key, size, style, cover, at, turns);
        if std::env::var("SETTLE_SEAT").is_ok_and(|v| v == "off")
            && let Some(b) = b
        {
            for p in crate::town::pieces(world, Some(b)) {
                let under = world
                    .get::<KitPiece>(p.entity)
                    .is_some_and(|k| matches!(k.piece.as_str(), "footing" | "door_steps"));
                if under {
                    world.despawn(p.entity);
                }
            }
            if let Some(mut t) = world.get_mut::<Transform>(b) {
                t.translation.y = at.y;
            }
        }
    }
    editor.build.building = None;
}

fn draw_roads(world: &mut World) {
    let lines: [(&str, &[[f64; 2]]); 4] = [
        (
            "street",
            &[
                [-46.0, 16.0],
                [-20.0, 5.0],
                [2.0, 0.0],
                [24.0, -9.0],
                [46.0, -8.0],
            ],
        ),
        ("track", &[[2.0, 0.0], [7.0, 20.0], [-5.0, 42.0]]),
        ("path", &[[24.0, -9.0], [31.0, -24.0], [24.0, -44.0]]),
        (
            "stream",
            &[[-46.0, -16.0], [-22.0, -17.0], [-2.0, -25.0], [10.0, -46.0]],
        ),
    ];
    for (kind, way) in lines {
        let pts: Vec<DVec3> = way
            .iter()
            .map(|p| spot(world, ROADS, aside(p[0], p[1], 0.0)))
            .collect();
        if let Some(kind) = crate::town_lines::find(kind) {
            crate::town_lines::lay(world, kind, &pts);
        }
    }
}

/// Whole places on hills (700 on), the roads by themselves (820 on), and single houses put down
/// on a hillside (830, 831). `SETTLE_ONLY` ("700,703") takes those pictures and builds only
/// their places; `SETTLE_WAIT` is the frames before each; `SETTLE_HOUR` the hour. `SETTLE_ROLL`
/// throws other dice for every place, `SETTLE_RUIN` lets them fall to ruin, `SETTLE_FOLK` is
/// for how many seconds the village's people live there first (712, 713 look at them).
/// `SETTLE_PARTS` ("orath") names whose parts the homes are made of, `SETTLE_ROOMS=1` builds them
/// wall by wall with rooms. `SETTLE_EVENING=off` keeps the windows dark, `SETTLE_WILD=off` the meadow bare;
/// `SETTLE_TRY` ("site bearing out up bearing out up lens; ...") takes trial views from 730 on.
pub fn kit_settle(dir: impl Into<PathBuf>) -> ShotScript {
    let mut views = vec![
        (
            700,
            view(
                0,
                [28.0, 150.0, 62.0],
                [0.0, 4.0, 2.0],
                40.0,
                "a_village_from_the_air",
            ),
        ),
        (
            701,
            view(
                0,
                [4.0, 62.0, 2.0],
                [-6.0, 10.0, 5.0],
                55.0,
                "down_the_village_street",
            ),
        ),
        (
            702,
            view(
                0,
                [70.0, 16.0, 2.4],
                [250.0, 12.0, 4.0],
                60.0,
                "the_village_market",
            ),
        ),
        (
            703,
            view(
                1,
                [24.0, 118.0, 34.0],
                [0.0, 2.0, 7.0],
                40.0,
                "a_castle_from_the_air",
            ),
        ),
        (
            704,
            view(
                1,
                [8.0, 74.0, 2.2],
                [0.0, 10.0, 9.0],
                50.0,
                "up_to_the_castle_gate",
            ),
        ),
        (
            705,
            view(
                1,
                [10.0, 22.0, 5.0],
                [180.0, 14.0, 6.0],
                62.0,
                "the_castle_court",
            ),
        ),
        (
            706,
            view(
                2,
                [32.0, 176.0, 84.0],
                [0.0, 4.0, 2.0],
                40.0,
                "a_walled_town_from_the_air",
            ),
        ),
        (
            707,
            view(
                2,
                [1.0, 42.0, 2.2],
                [0.0, 0.0, 5.0],
                58.0,
                "the_towns_main_street",
            ),
        ),
        (
            708,
            view(
                3,
                [35.0, 92.0, 30.0],
                [0.0, 3.0, 2.0],
                42.0,
                "a_hamlet_from_the_air",
            ),
        ),
        (
            709,
            view(
                3,
                [12.0, 34.0, 2.2],
                [-10.0, 6.0, 3.0],
                55.0,
                "the_hamlets_lane",
            ),
        ),
    ];
    let roads = [
        (
            820,
            aside(-33.0, 10.4, 1.7),
            aside(4.0, -1.0, 0.4),
            55.0,
            "down_the_street",
        ),
        (
            821,
            aside(13.0, 13.0, 6.5),
            aside(0.0, 0.5, 0.0),
            52.0,
            "where_a_track_joins_the_street",
        ),
        (
            822,
            aside(5.0, 13.0, 1.7),
            aside(1.0, 34.0, 0.0),
            55.0,
            "along_the_cart_track",
        ),
        (
            823,
            aside(26.5, -12.5, 1.7),
            aside(29.5, -34.0, 0.0),
            55.0,
            "along_the_path",
        ),
        (
            824,
            aside(-30.0, -12.0, 2.2),
            aside(-6.0, -23.0, 0.0),
            55.0,
            "along_the_stream",
        ),
        (
            825,
            aside(6.0, 52.0, 40.0),
            aside(0.0, -4.0, 0.0),
            45.0,
            "the_roads_from_the_air",
        ),
    ];
    for (n, name) in [
        (710, "a_front_garden"),
        (711, "flowers_along_the_wall"),
        (712, "people_out_together"),
        (713, "people_about_their_day"),
    ] {
        views.push((n, view(0, [0.0, 20.0, 9.0], [0.0; 3], 50.0, name)));
    }
    for (n, eye, to, lens, name) in roads {
        views.push((n, view(ROADS, eye, to, lens, name)));
    }
    let hands = [
        (
            830,
            aside(-31.0, 36.0, 3.0),
            aside(1.0, 0.0, 2.6),
            52.0,
            "one_click_each_on_a_hillside",
        ),
        (
            831,
            aside(-8.0, 17.0, 1.7),
            aside(1.0, 0.0, 2.8),
            58.0,
            "steps_up_to_the_door",
        ),
    ];
    for (n, eye, to, lens, name) in hands {
        views.push((n, view(HANDS, eye, to, lens, name)));
    }
    // (The roads and the hillside have to be asked for.)
    let asked = std::env::var("SETTLE_ONLY").is_ok();
    views.retain(|(n, _)| asked || *n < 820);
    settle(dir, SITES, views)
}

/// The places that are no village (`--script kit_places`): a farmstead, an abbey and two
/// camps, from the air and from within (880 on). The same variables as [`kit_settle`].
pub fn kit_places(dir: impl Into<PathBuf>) -> ShotScript {
    let views = [
        (
            0,
            [28.0, 92.0, 38.0],
            [0.0, 2.0, 1.0],
            42.0,
            "a_farmstead_from_the_air",
        ),
        (0, [6.0, 21.0, 1.9], [184.0, 9.0, 2.6], 60.0, "the_farmyard"),
        (
            2,
            [30.0, 124.0, 50.0],
            [0.0, 4.0, 3.0],
            42.0,
            "an_abbey_from_the_air",
        ),
        (
            2,
            [2.0, 40.0, 1.9],
            [0.0, 0.0, 5.5],
            60.0,
            "from_the_abbey_gate",
        ),
        (
            1,
            [26.0, 58.0, 25.0],
            [0.0, 1.0, 1.0],
            42.0,
            "a_camp_from_the_air",
        ),
        (
            1,
            [20.0, 9.0, 1.8],
            [186.0, 6.0, 1.6],
            62.0,
            "by_the_camp_fire",
        ),
        (
            3,
            [35.0, 21.0, 5.5],
            [0.0, 0.0, 0.6],
            48.0,
            "a_few_travellers",
        ),
    ];
    let named = views.into_iter().enumerate();
    let mut views: Vec<_> = named
        .map(|(i, (site, eye, to, lens, name))| (880 + i, view(site, eye, to, lens, name)))
        .collect();
    for (n, name) in [(887, "the_cloister_walk"), (888, "the_churchyard")] {
        views.push((n, view(2, [0.0, 20.0, 9.0], [0.0; 3], 50.0, name)));
    }
    settle(dir, PLACES, views)
}

/// Quarters of a city in one click (`--script kit_quarter`): a middling and a large one from
/// the air, over their roofs, down their street and down a lane (890 to 897).
pub fn kit_quarter(dir: impl Into<PathBuf>) -> ShotScript {
    const QUARTERS: Sites = [
        (Kind::Quarter, 1, 1),
        (Kind::Quarter, 2, 4),
        (Kind::Quarter, 0, 2),
        (Kind::Quarter, 1, 3),
    ];
    let mut views = Vec::new();
    for (site, names) in [
        [
            "a_quarter_from_the_air",
            "over_its_roofs",
            "down_its_street",
            "down_a_lane",
        ],
        [
            "a_large_quarter_from_the_air",
            "over_the_roofs_of_the_large_one",
            "down_the_street_of_the_large_one",
            "down_a_lane_of_the_large_one",
        ],
    ]
    .into_iter()
    .enumerate()
    {
        let k = site as f64;
        let [air, roofs, street, lane] = names;
        let (n, none) = (890 + 4 * site, [0.0; 3]);
        views.extend([
            (
                n,
                view(
                    site,
                    [30.0, 104.0 + 24.0 * k, 52.0],
                    [0.0, 2.0, 2.0],
                    42.0,
                    air,
                ),
            ),
            (
                n + 1,
                view(site, [50.0, 46.0, 17.0], [214.0, 14.0, 3.0], 50.0, roofs),
            ),
            (n + 2, view(site, none, none, 58.0, street)),
            (n + 3, view(site, none, none, 58.0, lane)),
        ]);
    }
    settle(dir, QUARTERS, views)
}

/// Finds a site for each of `places` that `views` look at, builds them and takes the views.
fn settle(dir: impl Into<PathBuf>, places: Sites, mut views: Vec<(usize, View)>) -> ShotScript {
    let wait = number("SETTLE_WAIT", 24.0) as u32;
    let hour = number("SETTLE_HOUR", 16.6);
    let only = std::env::var("SETTLE_ONLY").unwrap_or_default();
    let wanted = |n: usize| only.is_empty() || only.split(',').any(|s| s.trim().parse() == Ok(n));
    for (n, text) in std::env::var("SETTLE_TRY")
        .unwrap_or_default()
        .split(';')
        .enumerate()
    {
        let f: Vec<f64> = text
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if let [site, a, b, c, d, e, g, lens] = f[..] {
            let name = Box::leak(format!("trial_{n}").into_boxed_str());
            let site = (site as usize).min(HANDS);
            views.push((730 + n, view(site, [a, b, c], [d, e, g], lens as f32, name)));
        }
    }
    let trial = 730..800;
    views.retain(|(n, _)| wanted(*n) || trial.contains(n));
    let mut sites: Vec<usize> = views.iter().map(|(_, v)| v.site).collect();
    sites.sort_unstable();
    sites.dedup();
    let ghosts: Vec<usize> = sites.iter().copied().filter(|k| wanted(720 + k)).collect();

    let mut steps = vec![
        Step::Do(Box::new(|world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            crate::scene_ops::clear_scene(world);
            crate::landscape::create(world, editor);
            if std::env::var("SETTLE_WILD").map_or(true, |v| v != "off") {
                crate::town_clear::lay_mild_country(world);
            }
            editor.history.clear();
            editor.selection.clear();
            editor.build.town = "hill".into();
            editor.tool = Tool::Select;
            editor.grid = false;
            editor.icons = false;
            if let Some(mut f) = world.get_resource_mut::<engine_foliage::FoliageLoading>() {
                f.background = false;
            }
            if let Some(mut woods) = world.get_resource_mut::<engine_foliage::NearWoods>() {
                woods.background = false;
            }
        })),
        Step::Wait(6),
        Step::Do(Box::new(move |world, _| {
            survey(world);
            hold_hour(world, hour);
            if std::env::var("SETTLE_EVENING").is_ok_and(|v| v == "off") {
                world.resource_mut::<engine_kit::KitSettings>().evening = false;
            }
            // A clear evening: from above, the weather's haze lies over a place like milk.
            world.resource_mut::<FogSettings>().density = 40e-6;
            if let Some(mut weather) = world.get_resource_mut::<engine::world::WeatherState>() {
                weather.fog = 0.0;
                weather.cloud_cover = 0.0;
            }
        })),
        Step::Wait(3),
        Step::Do(Box::new(move |world, _| seek(world, &places))),
    ];
    for k in sites {
        if k == ROADS {
            steps.push(Step::Do(Box::new(|world, _| draw_roads(world))));
            steps.push(Step::Wait(2));
            continue;
        }
        if k == HANDS {
            steps.push(Step::Do(Box::new(|world, editor| {
                seek_steep(world);
                by_hand(world, editor);
            })));
            steps.push(Step::Wait(2));
            continue;
        }
        let (kind, size, roll) = places[k];
        let roll = roll + number("SETTLE_ROLL", 0.0) as u32;
        steps.push(Step::Do(Box::new(move |world, editor| {
            let turns = world.get_resource::<Found>().map_or(0, |f| f.turns);
            editor.tool = Tool::Build;
            editor.build.settle.kind = Some(kind);
            editor.build.settle.size = size;
            editor.build.settle.roll = roll;
            editor.build.settle.rooms = std::env::var("SETTLE_ROOMS").is_ok();
            if let Ok(look) = std::env::var("SETTLE_PARTS") {
                editor.build.settle.parts = look;
            }
            editor.build.turns = turns;
            let from = view(k, [30.0, 150.0, 70.0], [0.0, 0.0, 0.0], 42.0, "");
            look(world, editor, &from);
        })));
        if ghosts.contains(&k) {
            // The ghost, as it follows a cursor held over the middle of the place.
            steps.push(Step::Wait(6));
            steps.push(Step::Do(Box::new(move |world, editor| {
                let at = spot(world, k, [0.0, 0.0, 0.0]);
                if let Some(p) = editor.view.and_then(|v| v.project(at)) {
                    world
                        .resource_mut::<crate::egui_bridge::EguiInput>()
                        .injected
                        .push(egui::Event::PointerMoved(p));
                }
            })));
            steps.push(Step::Wait(wait));
            let name = format!("{}_the_ghost_of_a_{:?}", 720 + k, kind).to_lowercase();
            steps.push(Step::Shot(Box::leak(name.into_boxed_str())));
        }
        steps.push(Step::Do(Box::new(move |world, editor| {
            let at = spot(world, k, [0.0, 0.0, 0.0]);
            let turns = world.get_resource::<Found>().map_or(0, |f| f.turns);
            let started = std::time::Instant::now();
            crate::town::clear_ghost(world, &mut editor.build);
            editor.build.settle.kind = Some(kind);
            editor.build.settle.roll = roll;
            editor.build.settle.fallen = std::env::var("SETTLE_RUIN").is_ok();
            town_settle::plan_at(world, &mut editor.build.settle, turns, at);
            let planned = started.elapsed();
            let n = town_settle::build(world, editor);
            engine::core::log::info!(
                "settle: {kind:?} of {n} houses, laid out in {planned:.1?}, built in {:.1?}",
                started.elapsed() - planned
            );
            editor.build.settle.kind = None;
            editor.tool = Tool::Select;
            editor.selection.clear();
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::PointerGone);
        })));
        steps.push(Step::Wait(2));
    }
    let lived_in = number("SETTLE_FOLK", 0.0) as u32;
    if lived_in > 0 {
        let_them_live(&mut steps, hour, lived_in);
    }
    for (n, v) in views {
        let name = Box::leak(format!("{n}_{}", v.name).into_boxed_str());
        steps.push(Step::Do(Box::new(move |world, editor| {
            hold_hour(world, hour);
            match n {
                701 => look_down_the_street(world, editor, 0, 2.5..9.0),
                892 | 896 => look_down_the_street(world, editor, v.site, 4.0..9.0),
                893 | 897 => look_down_the_street(world, editor, v.site, 2.0..3.0),
                710 | 711 => look_at_a_garden(world, editor, n == 711),
                887 | 888 => look_at_the_abbey(world, editor, n == 888),
                712 | 713 => look_at_people(world, editor, n - 712),
                _ => look(world, editor, &v),
            }
        })));
        steps.push(Step::Wait(wait));
        steps.push(Step::Shot(name));
    }
    ShotScript::new(dir, steps)
}

/// Somebody's first minutes: the card of first steps in the courtyard a new scene has (950),
/// over the land its first button makes (951), with a village in hand (952), and with one
/// built (953). `START_WAIT` is the frames before each picture.
pub fn kit_start(dir: impl Into<PathBuf>) -> ShotScript {
    let wait = number("START_WAIT", 14.0) as u32;
    let hour = number("START_HOUR", 16.6);
    let shot = |steps: &mut Vec<Step>, name: &'static str| {
        steps.push(Step::Do(Box::new(move |world, _| hold_hour(world, hour))));
        steps.push(Step::Wait(wait));
        steps.push(Step::Shot(name));
    };
    let mut steps = vec![
        Step::Do(Box::new(|world, editor| {
            viewport_only(world);
            crate::editor::new_scene(world, editor);
            editor.selection.clear();
            editor.tool = Tool::Build;
            editor.grid = false;
            editor.icons = false;
        })),
        Step::Wait(4),
    ];
    shot(&mut steps, "950_start_here");
    steps.push(Step::Do(Box::new(|world, editor| {
        crate::town_start::take(0, world, editor);
        crate::town_clear::lay_mild_country(world);
        if let Some(mut f) = world.get_resource_mut::<engine_foliage::FoliageLoading>() {
            f.background = false;
        }
        if let Some(mut woods) = world.get_resource_mut::<engine_foliage::NearWoods>() {
            woods.background = false;
        }
    })));
    steps.push(Step::Wait(6));
    shot(&mut steps, "951_your_land");
    // The cursor a little right of the middle, clear of the panel.
    let hold = |world: &mut World, editor: &mut Editor| {
        if let Some(v) = editor.view {
            let p = v.screen.lerp_inside(egui::vec2(0.6, 0.56));
            world
                .resource_mut::<crate::egui_bridge::EguiInput>()
                .injected
                .push(egui::Event::PointerMoved(p));
        }
    };
    steps.push(Step::Do(Box::new(move |world, editor| {
        crate::town_start::take(1, world, editor);
        editor.build.settle.roll = 1;
        hold(world, editor);
    })));
    shot(&mut steps, "952_a_village_in_hand");
    steps.push(Step::Do(Box::new(move |world, editor| {
        crate::town::clear_ghost(world, &mut editor.build);
        let n = town_settle::build(world, editor);
        engine::core::log::info!("start: a village of {n} houses");
        editor.build.settle.kind = None;
    })));
    shot(&mut steps, "953_a_village_built");
    ShotScript::new(dir, steps)
}
