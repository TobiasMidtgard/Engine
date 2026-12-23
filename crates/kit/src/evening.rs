//! What a town does when evening comes: windows light up one after another as it gets dark and
//! go out again at bedtime, their light falls on the street, and chimneys smoke while there is
//! a fire under them.
//!
//! Nothing of it is saved. When each window is lit and each hearth is burning follows from
//! where it stands and the hour of [`engine_world::WeatherState`].

use bevy_ecs::prelude::*;
use engine_assets::Assets;
use engine_core::math::{DVec3, Quat, Vec3, smoothstep};
use engine_core::prelude::*;
use engine_render::{FogShape, FogVolume, Image, MaterialRef, MeshRenderer, PointLight};
use engine_world::{FocusPoints, WeatherState};

use crate::pattern::EVENINGS;
use crate::pieces::walls;
use crate::{Art, KitPart, KitPiece, KitSettings, Mat, Style};

/// On the lit room behind a window's panes.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct KitEvening {
    /// What its house has in common, and its storey.
    house: u32,
    level: i32,
    /// Found once it is known where it stands; the inner `None`: nobody has a light there.
    habits: Option<Option<Habits>>,
    /// Its light falls on the street now.
    glows: bool,
}

/// When the light behind a window is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Habits {
    /// How dark it is when somebody lights a candle: 0 noon, 1 night.
    dusk: f32,
    /// When they put it out, hours; past 24 is after midnight.
    bed: f32,
    /// When they get up, for those who are up before the sun.
    up: Option<f32>,
    /// What falls on the street before it, lumens.
    lumens: f32,
    /// Which room one sees, and how bright it is.
    room: u8,
    bright: f32,
}

/// A window's light on the ground before it, there while the window is lit.
#[derive(Component)]
pub struct KitGlow;

/// A number 0 to 1 out of a seed, its `k`th.
fn part_of(seed: u32, k: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9e37_79b9) ^ k.wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 15)).wrapping_mul(0xc2b2_ae35);
    h = (h ^ (h >> 13)).wrapping_mul(0x27d4_eb2f);
    ((h ^ (h >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}

/// A seed of a place in the world, a quarter of a meter wide.
pub(crate) fn place(at: DVec3) -> u32 {
    let cell = |v: f64| (v * 4.0).round() as i64 as u32;
    let mut h = 0x811c_9dc5u32;
    for v in [cell(at.x), cell(at.y), cell(at.z)] {
        h = (h ^ v).wrapping_mul(0x0100_0193);
        h ^= h >> 13;
    }
    h
}

impl KitEvening {
    pub fn new(piece: &KitPiece) -> KitEvening {
        KitEvening {
            house: piece.seed % 25,
            level: piece.level,
            habits: None,
            glows: false,
        }
    }
}

/// How near a window's light on the ground is shown, meters: a city has a thousand windows.
const GLOW_REACH: f64 = 70.0;

impl Habits {
    /// Of the room at `seed` in a house, on its storey `level`; `None` where nobody has a light
    /// tonight.
    pub fn of(seed: u32, house: u32, level: i32) -> Option<Habits> {
        let f = |k| part_of(seed, k);
        if f(0) < 0.24 {
            return None;
        }
        // Light on the street from its own storey, and not at every window: neighbours share
        // a pool.
        let low = level == 0 && f(1) < 0.6;
        // (A house goes to bed together, more or less.)
        let late = part_of(house, 40);
        Some(Habits {
            dusk: 0.62 + 0.3 * f(2),
            bed: 21.3 + 2.8 * late * late + 0.9 * f(3),
            up: (f(4) < 0.35).then(|| 4.8 + 1.4 * f(5)),
            lumens: if low { 130.0 + 90.0 * f(6) } else { 0.0 },
            room: (f(7) * EVENINGS as f32) as u8 % EVENINGS,
            bright: 0.55 + 0.6 * f(8),
        })
    }

    /// Of somebody who lights a lamp at dusk and is in bed by eleven.
    pub fn plain() -> Habits {
        Habits {
            dusk: 0.72,
            bed: 23.0,
            up: None,
            lumens: 0.0,
            room: 0,
            bright: 1.0,
        }
    }

    /// Whether it is lit at `hour` when it is `dark` (0 noon, 1 night).
    pub fn lit(&self, hour: f32, dark: f32) -> bool {
        if dark < self.dusk {
            return false;
        }
        if hour < 12.0 {
            hour + 24.0 < self.bed || self.up.is_some_and(|up| hour > up)
        } else {
            hour < self.bed
        }
    }
}

/// How dark it is for whoever sits by a window: 0 noon, 1 night, and a storm in between. Under
/// a closed grey sky people light their lamps earlier, though not at noon.
pub(crate) fn dark(w: &WeatherState) -> f32 {
    let grey = 0.35 * smoothstep(0.6, 0.9, w.cloud_cover);
    1.0 - w.daylight() * (1.0 - grey.max(0.75 * w.storm))
}

/// Lights the windows and puts them out.
pub(crate) fn windows(
    mut commands: Commands,
    settings: Res<KitSettings>,
    weather: Option<Res<WeatherState>>,
    focus: Option<Res<FocusPoints>>,
    mut images: Option<ResMut<Assets<Image>>>,
    mut panes: Query<(
        Entity,
        &mut KitEvening,
        &mut MeshRenderer,
        &GlobalTransform,
        Option<&Children>,
    )>,
    lights: Query<(), With<KitGlow>>,
) {
    let Some(weather) = weather else {
        return;
    };
    let (hour, dark) = (weather.time_of_day_h, dark(&weather));
    for (e, mut evening, mut renderer, at, children) in &mut panes {
        // (Where a new one stands is known a frame later.)
        if evening.is_added() {
            continue;
        }
        let habits = match evening.habits {
            Some(known) => known,
            None => {
                let found = Habits::of(place(at.translation()), evening.house, evening.level);
                evening.habits = Some(found);
                found
            }
        };
        let Some(habits) = habits else {
            continue;
        };
        let lit = settings.evening && habits.lit(hour, dark);
        if renderer.visible != lit {
            renderer.visible = lit;
            let art = Mat::Drawn(Art::Evening(habits.room));
            if lit
                && let (MaterialRef::Inline(m), Some(images)) =
                    (&mut renderer.material, &mut images)
            {
                *m = crate::material(art);
                m.emissive_strength *= habits.bright;
                crate::wear(m, art, images);
            }
        }
        // (A little further out than in, so that one step does not turn it on and off.)
        let reach = GLOW_REACH * if evening.glows { 1.15 } else { 1.0 };
        let near = |f: &FocusPoints| f.distance(at.translation()) < reach;
        let glows = lit && habits.lumens > 0.0 && focus.as_deref().is_none_or(near);
        if glows == evening.glows {
            continue;
        }
        evening.glows = glows;
        if glows {
            // Just inside, so that it falls out over the sill and not on the wall itself.
            commands.spawn((
                KitGlow,
                Transform::from_xyz(0.0, 1.75, -0.45),
                PointLight {
                    color: [1.0, 0.66, 0.34],
                    intensity_lm: habits.lumens,
                    range: 7.0,
                    radius: 0.12,
                },
                ChildOf(e),
            ));
        } else {
            for c in children.into_iter().flatten() {
                if lights.contains(*c) {
                    commands.entity(*c).despawn();
                }
            }
        }
    }
}

/// The lantern by a door, whose light falls on the step before it from dusk to dawn.
#[derive(Component, Debug, Clone, Copy)]
pub struct KitLantern {
    lit: bool,
}

/// Gives a door's lantern its light.
pub(crate) fn lantern(commands: &mut Commands, e: Entity, piece: &KitPiece) {
    // (Vantress lights its own streets; nobody lights a ruin.)
    if piece.style == Style::Lacquer || !piece.ruin.is_none() {
        return;
    }
    if let Some(at) = walls::lantern_at(piece) {
        commands.spawn((
            KitPart,
            Transform::from_translation(at.as_dvec3()),
            KitLantern { lit: false },
            ChildOf(e),
        ));
    }
}

/// Lights the lanterns by the doors near the player.
pub(crate) fn lanterns(
    mut commands: Commands,
    settings: Res<KitSettings>,
    weather: Option<Res<WeatherState>>,
    focus: Option<Res<FocusPoints>>,
    mut all: Query<(Entity, &mut KitLantern, &GlobalTransform)>,
) {
    let Some(weather) = weather else {
        return;
    };
    let dark = dark(&weather);
    for (e, mut lantern, at) in &mut all {
        if lantern.is_added() {
            continue;
        }
        let reach = GLOW_REACH * if lantern.lit { 1.15 } else { 1.0 };
        let near = |f: &FocusPoints| f.distance(at.translation()) < reach;
        let dusk = 0.55 + 0.2 * part_of(place(at.translation()), 1);
        let lit = settings.evening && dark > dusk && focus.as_deref().is_none_or(near);
        if lit == lantern.lit {
            continue;
        }
        lantern.lit = lit;
        if lit {
            commands.entity(e).insert(PointLight {
                color: [1.0, 0.64, 0.32],
                intensity_lm: 170.0,
                range: 7.5,
                radius: 0.08,
            });
        } else {
            commands.entity(e).remove::<PointLight>();
        }
    }
}

/// A body of smoke over a chimney: the thick foot in the flue's draught, or what the wind has
/// drawn out of it.
#[derive(Component, Debug, Clone, Copy)]
pub struct KitSmoke {
    /// The chimney's mouth, in its piece's frame.
    mouth: Vec3,
    drift: bool,
    /// The wind it leans with (it takes a while to come round).
    wind: Vec3,
}

/// Chimneys further from the player than this show no smoke, meters. (The renderer draws the
/// 64 bodies of fog nearest the eye.)
const SMOKE_REACH: f64 = 170.0;

/// How well the fire under a chimney burns at `hour`, 0 to 1: up for breakfast, let down by
/// day but where somebody cooks or it is cold, high again from the afternoon till bedtime.
pub fn burning(seed: u32, hour: f32, celsius: f32) -> f32 {
    let f = |k| part_of(seed ^ 0x77a1, k);
    let step = |a: f32, b: f32, x: f32| engine_core::math::smoothstep(a, b, x);
    let shift = f(0) - 0.5;
    let morning = step(5.2, 6.4, hour + shift) * (1.0 - step(8.4, 9.8, hour + shift));
    let evening = step(15.6, 17.4, hour + shift) * (1.0 - step(21.6, 23.4, hour + shift));
    let cold = step(9.0, -2.0, celsius);
    let day = if f(1) < 0.45 { 0.55 } else { 0.0 };
    let day = f32::max(day, cold) * step(6.0, 8.0, hour) * (1.0 - step(20.0, 22.0, hour));
    morning.max(evening).max(day).max(cold * 0.5)
}

/// Gives a chimney its smoke.
pub(crate) fn chimney(commands: &mut Commands, e: Entity, piece: &KitPiece) {
    // (Vantress's own chimneys smoke with the city; a ruin's are cold.)
    if piece.piece != "chimney" || piece.style == Style::Lacquer || !piece.ruin.is_none() {
        return;
    }
    flue(commands, e, Vec3::new(0.0, piece.size().y + 0.1, 0.6));
}

/// Lets smoke out at `mouth`, in the frame of the piece `e`.
pub(crate) fn flue(commands: &mut Commands, e: Entity, mouth: Vec3) {
    for drift in [false, true] {
        commands.spawn((
            KitPart,
            Transform::from_translation(mouth.as_dvec3()),
            KitSmoke {
                mouth,
                drift,
                wind: Vec3::ZERO,
            },
            FogVolume {
                shape: FogShape::Ellipsoid,
                density: 0.0,
                ..Default::default()
            },
            ChildOf(e),
        ));
    }
}

/// Smoke goes up from the hearths that burn, and over with the wind.
pub(crate) fn smoke(
    time: Res<Time>,
    settings: Res<KitSettings>,
    weather: Option<Res<WeatherState>>,
    focus: Option<Res<FocusPoints>>,
    mut bodies: Query<(&ChildOf, &mut KitSmoke, &mut Transform, &mut FogVolume)>,
    chimneys: Query<&GlobalTransform>,
) {
    let Some(weather) = weather else {
        return;
    };
    let ease = (time.delta_secs() * 0.3).min(1.0);
    for (parent, mut body, mut at, mut fog) in &mut bodies {
        let Ok(stands) = chimneys.get(parent.parent()) else {
            continue;
        };
        let seed = place(stands.translation());
        let near = focus
            .as_ref()
            .is_none_or(|f| f.distance(stands.translation()) < SMOKE_REACH);
        let heat = if near && settings.evening {
            burning(seed, weather.time_of_day_h, weather.temperature_c)
        } else {
            0.0
        };
        if heat < 0.02 {
            if fog.density != 0.0 {
                fog.density = 0.0;
            }
            continue;
        }
        let mut wind = weather.wind;
        wind.y = 0.0;
        body.wind = if body.wind == Vec3::ZERO {
            wind + Vec3::X * 1e-3
        } else {
            body.wind.lerp(wind, ease)
        };
        // Into the chimney's frame, which only ever turns about the upright.
        let local = stands.rotation().inverse() * body.wind;
        let (along, blow) = (local.normalize_or_zero(), local.length());
        // Lying over: upright in a calm, flat along the roofs in a gale.
        let over = blow / (blow + 5.0);
        let s = (0.75 + 0.4 * part_of(seed, 9)) * (0.7 + 0.3 * heat);
        let soot = 0.4 + 0.2 * part_of(seed, 11);
        let across = Vec3::Y.cross(along).normalize_or(Vec3::X);
        let (up, down, wide, tall, density, lean, falloff, noise, wisps) = if body.drift {
            (
                3.0 - 1.6 * over,
                3.6 * over,
                0.75 + 0.1 * over,
                2.3 + 0.5 * over,
                0.17,
                1.45 * over,
                0.65,
                0.75,
                1.3,
            )
        } else {
            (
                0.85 - 0.25 * over,
                0.55 * over,
                0.32,
                0.95,
                0.6,
                0.9 * over,
                0.22,
                0.45,
                0.6,
            )
        };
        let to = body.mouth + (Vec3::Y * up + along * down) * s;
        *at = Transform::from_translation(to.as_dvec3())
            .with_rotation(Quat::from_axis_angle(across, lean));
        fog.half_extents = [wide * s, tall * s, wide * s];
        fog.density = density * heat;
        let pale = soot + if body.drift { 0.1 } else { 0.0 };
        fog.albedo = [pale, pale * 0.98, pale * 0.95];
        fog.edge_falloff = falloff * s;
        fog.noise = noise;
        fog.noise_scale = wisps;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_village_lights_up_and_goes_to_bed() {
        let rooms: Vec<Option<Habits>> = (0..400u32)
            .map(|k| {
                let at = DVec3::new((k % 20) as f64 * 4.0, (k % 2) as f64 * 3.0, k as f64);
                Habits::of(place(at), k / 8 % 25, k as i32 % 2)
            })
            .collect();
        let lit = |hour: f32, dark: f32| {
            let n = rooms.iter().flatten().filter(|r| r.lit(hour, dark)).count();
            n as f32 / rooms.len() as f32
        };
        assert_eq!(lit(12.0, 0.0), 0.0);
        let (first, all) = (lit(18.4, 0.75), lit(20.0, 1.0));
        assert!(first > 0.15 && first < 0.6, "{first} at dusk");
        assert!(all > 0.65 && all < 0.85, "{all} in the evening");
        assert!(lit(0.5, 1.0) < 0.35, "{} after midnight", lit(0.5, 1.0));
        assert!(lit(3.0, 1.0) < 0.02, "{} at three", lit(3.0, 1.0));
        let early = lit(5.9, 0.95);
        assert!(early > 0.05 && early < 0.35, "{early} before dawn");
    }

    #[test]
    fn lamps_are_lit_earlier_under_a_grey_sky() {
        let at = |sun: f32, cloud_cover: f32| {
            let mut w = WeatherState::default();
            (w.sun_direction, w.cloud_cover, w.storm) =
                (Vec3::new(1.0, sun, 0.0), cloud_cover, 0.0);
            dark(&w)
        };
        // The sun five degrees up, with a clear sky and a closed one.
        assert!(at(0.08, 0.2) < 0.55, "{}", at(0.08, 0.2));
        assert!(at(0.08, 0.95) > 0.65, "{}", at(0.08, 0.95));
        // At noon nobody lights one because of a few clouds, nor in houses of parts, where it
        // counts as 0.2 darker.
        assert!(at(0.8, 1.0) + 0.2 < 0.6, "{}", at(0.8, 1.0));
        assert!(at(-0.3, 0.0) > 0.99);
    }

    #[test]
    fn hearths_burn_when_people_are_at_home() {
        let mean = |hour: f32, celsius: f32| {
            (0..200u32)
                .map(|s| burning(s * 31, hour, celsius))
                .sum::<f32>()
                / 200.0
        };
        assert!(mean(19.0, 14.0) > 0.95);
        assert!(mean(7.0, 14.0) > 0.7);
        assert!(mean(13.0, 14.0) < 0.4 && mean(13.0, 14.0) > 0.1);
        assert!(mean(2.0, 14.0) < 0.02);
        assert!(mean(13.0, -5.0) > 0.9);
    }
}
