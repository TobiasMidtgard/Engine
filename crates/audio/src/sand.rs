//! Sandstorms heard: the dust the weather lays over the land (its `"sandstorm"` layer in
//! [`Obscurance`], how thick the air is at the listener) driven by the wind.
//!
//! * **Grains**: sand hissing along the ground and pelting your clothes and face, as loud as the
//!   air is thick with it and the wind drives it, gust by gust (a recording of sand streaming
//!   over a dune; [`SAND_GRAIN_BEDS`]).
//! * **The storm**: in a sandstorm's body and its wall's dense head, the deep roar of the dust
//!   cloud round you ([`SAND_ROAR_BEDS`]), under the wind's own gale (`ambience::WindSound`).
//! * **Coming**: a dust wall upwind is heard before it arrives, its roar growing as it
//!   nears ([`upwind_dust`]).
//! * Without the recordings the blowing snow's grains and hiss stand in
//!   ([`crate::hail::SnowSound`], which was made to sound like blown sand).
//!
//! Under a roof or indoors it is the storm beyond the walls: the roar quieter, the grains a
//! faint rattle.

use std::sync::Arc;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::{Env, Obscurance};

use crate::hail::{BedStretch, SnowSound};
use crate::systems::keep_bed;
use crate::{Audio, AudioSettings, PlayOptions, VoiceId};

/// The weather's dust layer in [`Obscurance`].
pub const SANDSTORM_LAYER: &str = "sandstorm";
/// What a sandstorm's body hides per meter at the ground (the weather's `dust_extinction(1)`:
/// about 250 m seen), 1/m; its wall's head is denser still, about three times.
pub const STORM_EXTINCTION: f32 = 0.0157;
/// The weather's dust extinction grows as dust^1.7.
const DUST_POWER: f32 = 1.7;
/// Thinner dust than this is not heard.
pub const LEAST_DUST: f32 = 0.08;

/// Sand streaming over a dune, close: the grains' hiss.
pub const SAND_GRAIN_BEDS: &[BedStretch] = &[BedStretch {
    path: "fetched/audio/weather/sand/vrymaa_sand_825860.ogg",
    from: 68.0,
    to: 127.0,
    rms: 0.0193,
}];
/// A sandstorm's roar.
pub const SAND_ROAR_BEDS: &[BedStretch] = &[BedStretch {
    path: "fetched/audio/weather/sand/craigsmith_sand_438877.ogg",
    from: 1.0,
    to: 68.0,
    rms: 0.0432,
}];

/// The grains' level (RMS) in a sandstorm's body at [`GRAIN_WIND`].
const GRAIN_LEVEL: f32 = 0.032;
const GRAIN_WIND: f32 = 12.0;
/// The roar's level in a sandstorm's body at [`ROAR_WIND`].
const ROAR_LEVEL: f32 = 0.03;
const ROAR_WIND: f32 = 14.0;

/// How dusty the air is: 0 clear, 1 a sandstorm's body, up to about 1.9 in a wall's head; from
/// the extinction (1/m) the dust layer has there.
pub fn dustiness(extinction: f32) -> f32 {
    if extinction.is_nan() || extinction <= 0.0 {
        return 0.0;
    }
    (extinction / STORM_EXTINCTION)
        .powf(1.0 / DUST_POWER)
        .min(2.0)
}

/// How hard the wind drives sand, against `full` m/s (calm air stirs a little).
fn driven(wind: f32, full: f32) -> f32 {
    (wind / full).clamp(0.25, 1.6)
}

/// The grains' level: as thick as the dust is and as hard as the wind drives it; `sheltered`
/// 0 in the open, 1 indoors.
pub fn grain_level(dust: f32, wind: f32, sheltered: f32) -> f32 {
    if dust < LEAST_DUST {
        return 0.0;
    }
    GRAIN_LEVEL * dust.min(1.6) * driven(wind, GRAIN_WIND) * (1.0 - 0.85 * sheltered)
}

/// The storm's roar: only in thick dust.
pub fn roar_level(dust: f32, wind: f32, sheltered: f32) -> f32 {
    let thick = smooth(0.35, 1.2, dust);
    if thick <= 0.0 {
        return 0.0;
    }
    ROAR_LEVEL
        * thick
        * (dust / 1.2).clamp(0.6, 1.4)
        * driven(wind, ROAR_WIND)
        * (1.0 - 0.6 * sheltered)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Upwind distances a coming dust wall is heard from (m), and how much of its roar each
/// carries.
const UPWIND: [(f32, f32); 3] = [(120.0, 0.75), (350.0, 0.5), (800.0, 0.3)];

/// The thickest dust coming on the wind, weighed by how far off it is: a dust wall's roar is
/// heard before it arrives. `at(d)` is the dustiness `d` m upwind; `toward` the way upwind.
pub fn upwind_dust(toward: engine_core::math::Vec3, at: impl Fn(f32) -> f32) -> f32 {
    if toward.x.hypot(toward.z) < 1.0 {
        return 0.0;
    }
    UPWIND
        .iter()
        .map(|&(d, carry)| at(d) * carry)
        .fold(0.0, f32::max)
}

/// The dust layer alone, out of everything that dims the air.
fn dust_only(all: &Obscurance) -> Option<Obscurance> {
    layer_only(all, SANDSTORM_LAYER)
}

/// One layer (`name`) alone, out of everything that dims the air; `None` while it is not there.
pub(crate) fn layer_only(all: &Obscurance, name: &str) -> Option<Obscurance> {
    all.names().any(|n| n == name).then(|| {
        let mut only = all.clone();
        let others: Vec<String> = only
            .names()
            .filter(|n| *n != name)
            .map(str::to_string)
            .collect();
        for n in others {
            only.remove(&n);
        }
        only
    })
}

/// The sandstorm's voices.
#[derive(Default)]
pub struct Sandstorm {
    grains: VoiceId,
    roar: VoiceId,
    /// The stand-in, while the recordings are missing.
    modelled: VoiceId,
    /// Dust at the ears, smoothed, and when it was last read.
    dust: f32,
    /// The thickest dust coming on the wind, as far as it is heard ([`upwind_dust`]).
    coming: f32,
    next_read: f64,
    layer: Option<Arc<Obscurance>>,
}

/// Sand blowing round the listener in a sandstorm (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn sandstorm_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    env: Env,
    time: Res<Time>,
    obscurance: Option<Res<Obscurance>>,
    indoors: Option<Res<engine_world::Indoors>>,
    mut recordings: ResMut<crate::recordings::Recordings>,
    mut state: Local<Sandstorm>,
) {
    if !audio.is_running() {
        return;
    }
    let st = &mut *state;
    let now = time.real_elapsed_secs_f64();
    let p = audio.listener_position();
    if obscurance.as_ref().is_some_and(|o| o.is_changed()) || st.layer.is_none() {
        st.layer = obscurance.as_deref().and_then(dust_only).map(Arc::new);
    }
    if now >= st.next_read {
        st.next_read = now + 0.25;
        let ground = env.ground(p).map_or(p.y - 1.7, |g| g.height);
        // At head height over the ground (a raised listener hears the dust round them).
        let at = DVec3::new(p.x, p.y.min(ground + 1.7), p.z);
        let want = st
            .layer
            .as_ref()
            .map_or(0.0, |l| dustiness(l.extinction(at)));
        st.dust += (want - st.dust) * 0.3;
        if want == 0.0 && st.dust < 0.01 {
            st.dust = 0.0;
        }
        let toward = -env.wind(p);
        let coming = st.layer.as_ref().map_or(0.0, |l| {
            upwind_dust(toward, |d| {
                dustiness(l.extinction(
                    at + DVec3::new(toward.x as f64, 0.0, toward.z as f64).normalize_or_zero()
                        * d as f64,
                ))
            })
        });
        st.coming += (coming - st.coming) * 0.3;
    }
    let on = settings.weather_ambience && (st.dust >= LEAST_DUST || st.coming >= LEAST_DUST);
    let sheltered = indoors
        .as_deref()
        .map_or(0.0, |i| crate::rooms::indoors_amount(i, p));
    let wind = env.wind(p).length();
    let (grain, roar) = if on {
        (
            grain_level(st.dust, wind, sheltered),
            roar_level(st.dust.max(st.coming), wind, sheltered),
        )
    } else {
        (0.0, 0.0)
    };
    keep_bed(
        &mut audio,
        &mut recordings,
        &mut st.grains,
        SAND_GRAIN_BEDS,
        grain,
        true,
    );
    keep_bed(
        &mut audio,
        &mut recordings,
        &mut st.roar,
        SAND_ROAR_BEDS,
        roar,
        true,
    );
    // The stand-in: the blowing snow's grains, while the grains' recording is missing.
    let stand_in = on && !audio.is_playing(st.grains);
    if stand_in {
        if !audio.is_playing(st.modelled) {
            let seed = audio.next_seed();
            let fs = audio.sample_rate();
            st.modelled = audio.play(
                SnowSound::new(fs, seed),
                PlayOptions::ambience().outdoors().fade_in(2.0),
            );
        }
        let snow = 2.0 * (st.dust * (1.0 - 0.85 * sheltered)).powi(2);
        audio.set_param(st.modelled, "snow", snow);
        audio.set_param(st.modelled, "wind", wind.max(8.0));
    } else if !st.modelled.is_none() {
        audio.stop(st.modelled, 2.0);
        st.modelled = VoiceId::NONE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dust_is_heard_by_how_thick_it_is_and_how_hard_it_blows() {
        assert_eq!(dustiness(0.0), 0.0);
        assert!((dustiness(STORM_EXTINCTION) - 1.0).abs() < 1e-4);
        // A wall's head (three times the body's extinction) is thicker still.
        assert!(dustiness(3.0 * STORM_EXTINCTION) > 1.8);
        // Clear air and a dust haze are silent; a storm's grains hiss, louder in a stronger wind.
        assert_eq!(grain_level(0.0, 12.0, 0.0), 0.0);
        assert!(grain_level(1.0, 12.0, 0.0) > grain_level(0.4, 12.0, 0.0));
        assert!(grain_level(1.0, 18.0, 0.0) > grain_level(1.0, 8.0, 0.0));
        // The roar only in thick dust; walls take most of it.
        assert_eq!(roar_level(0.3, 14.0, 0.0), 0.0);
        assert!(roar_level(1.5, 14.0, 0.0) > roar_level(1.0, 14.0, 0.0));
        assert!(roar_level(1.0, 14.0, 1.0) < 0.5 * roar_level(1.0, 14.0, 0.0));
        assert!(grain_level(1.0, 12.0, 1.0) < 0.2 * grain_level(1.0, 12.0, 0.0));
    }

    struct Wall;
    impl engine_world::ObscuranceQuery for Wall {
        fn transmittance(&self, _: DVec3, _: DVec3) -> f32 {
            0.5
        }
        fn extinction(&self, p: DVec3) -> f32 {
            if p.x > 0.0 { STORM_EXTINCTION } else { 0.0 }
        }
    }
    struct Smoke;
    impl engine_world::ObscuranceQuery for Smoke {
        fn transmittance(&self, _: DVec3, _: DVec3) -> f32 {
            0.1
        }
        fn extinction(&self, _: DVec3) -> f32 {
            0.5
        }
    }

    #[test]
    fn a_dust_wall_is_heard_coming_on_the_wind() {
        use engine_core::math::Vec3;
        // A wall 300 m upwind: its roar comes on, fainter than when it is over you.
        let wall = |d: f32| if d > 300.0 { 1.8 } else { 0.0 };
        let coming = upwind_dust(Vec3::new(-14.0, 0.0, 0.0), wall);
        assert!(coming > 0.5 && coming < 1.8, "{coming}");
        assert!(roar_level(coming, 14.0, 0.0) > 0.0);
        assert!(roar_level(coming, 14.0, 0.0) < roar_level(1.8, 14.0, 0.0));
        // In calm air nothing comes on the wind.
        assert_eq!(upwind_dust(Vec3::ZERO, wall), 0.0);
    }

    #[test]
    fn only_the_dust_counts_not_smoke_or_fog() {
        let mut all = Obscurance::default();
        all.set("smoke", Arc::new(Smoke));
        assert!(dust_only(&all).is_none());
        all.set(SANDSTORM_LAYER, Arc::new(Wall));
        let dust = dust_only(&all).unwrap();
        assert_eq!(dust.extinction(DVec3::new(-5.0, 1.0, 0.0)), 0.0);
        assert!((dust.extinction(DVec3::new(5.0, 1.0, 0.0)) - STORM_EXTINCTION).abs() < 1e-6);
        // The whole air still has its smoke.
        assert!(all.extinction(DVec3::new(-5.0, 1.0, 0.0)) > 0.4);
    }
}
