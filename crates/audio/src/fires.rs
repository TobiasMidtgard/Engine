//! Fires near the listener. Burning ground (cells of [`HeatField`] hot enough for flames) is
//! gathered into patches, each played as one [`FireSound`] sized by its burning area, and
//! burning [`Combustible`]s (trees, buildings, props) play on their own. Only the loudest few
//! play; the rest fade out.

use std::collections::HashMap;

use engine_core::math::{DVec3, IVec2, Vec3};
use engine_core::prelude::*;
use engine_world::{BurnState, Combustible, Env};

use crate::ambience::{CollapseSound, FireSound, FireTakes};
use crate::layers::{Layer, Layered};
use crate::recordings::{Recording, Recordings};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions, Sound, VoiceId};

/// A recording of a big fire, layered under the synthesis of the larger ones.
pub const FIRE_BED: &str = "fetched/audio/ambience/fire/craigsmith_large_fire_483318.ogg";
/// Debris and timbers coming down, under a collapse's crash.
pub const COLLAPSE_DEBRIS: &str = "fetched/audio/ambience/fire/craigsmith_collapse_487142.ogg";
/// Timbers creaking under strain, under a collapse's groan.
pub const TIMBER_CREAK: &str = "fetched/audio/ambience/fire/craigsmith_creak_483355.ogg";

/// How much of the recorded fire is under a fire of `size` m², as a share of the level the
/// synthesis gives it: none for a campfire (it's a house fire), all from a burning room up.
fn fire_bed_curve(size: f32) -> f32 {
    let x = ((size - 6.0) / 44.0).clamp(0.0, 1.0);
    FireSound::level(size) * x * x * (3.0 - 2.0 * x)
}

/// A fire of `size` m²: the synthesis over recorded fires of its size (`takes`), or, where
/// those haven't loaded, with the one recorded big fire under it when that is loaded.
pub(crate) fn fire_sound(
    fs: f32,
    size: f32,
    seed: u64,
    bed: Option<&Recording>,
    takes: FireTakes,
) -> Box<dyn Sound> {
    let mut fire = FireSound::new(fs, seed).with_takes(takes, seed);
    fire.set_param("size", size);
    if fire.is_recorded() {
        return Box::new(fire);
    }
    let Some(rec) = bed else {
        return Box::new(fire);
    };
    // Start anywhere in it so two fires don't roar in unison.
    let start = (seed % 1000) as f32 / 1000.0 * rec.secs * 0.8;
    let Some(stream) = rec.open(fs, start, Some(0.0)) else {
        return Box::new(fire);
    };
    // At full share the recording sits at 0.9 of the synthesis's RMS (0.15 × its level).
    let mut s = Layered::new(fire, fs).with(
        Layer::new(stream)
            .gain(rec.gain_for(0.135))
            .follow("size", fire_bed_curve),
    );
    s.set_param("size", size);
    Box::new(s)
}

/// A collapse of `fuel_kg`: the synthesized groan and crash, the recorded timbers creaking
/// under it until they give, and recorded debris coming down from the crash on.
pub(crate) fn collapse_sound(
    fs: f32,
    fuel_kg: f32,
    seed: u64,
    debris: Option<&Recording>,
    creak: Option<&Recording>,
) -> Box<dyn Sound> {
    let c = CollapseSound::new(fs, fuel_kg, seed);
    let crash = c.crash_secs();
    let scale = (fuel_kg.max(1.0) / 400.0).powf(0.4);
    let mut s = Layered::new(c, fs);
    if let Some(rec) = creak
        && let Some(stream) = rec.open(fs, (seed % 997) as f32 / 997.0 * rec.secs * 0.8, None)
    {
        s = s.with(
            Layer::new(stream)
                .gain(rec.gain_for(0.013 * scale))
                .until_secs(crash + 0.1, 0.25, fs),
        );
    }
    if let Some(rec) = debris
        && let Some(stream) = rec.open(fs, 0.0, None)
    {
        s = s.with(
            Layer::new(stream)
                .gain(rec.gain_for(0.04 * scale))
                .from_secs(crash, fs)
                .until_secs(crash + 6.0, 1.5, fs),
        );
    }
    Box::new(s)
}

/// Fires farther away than this aren't played, meters.
pub const FIRE_RANGE_M: f64 = 90.0;
/// Most fires playing at once.
pub const FIRE_VOICES: usize = 5;
/// Ground hotter than this (°C above ambient) is in flames.
pub const FLAME_C: f32 = 300.0;
/// Burning ground is gathered into square patches this wide, meters.
const PATCH_M: f64 = 10.0;
/// How often the fires are gathered again, seconds.
const SCAN_INTERVAL: f64 = 0.25;
/// A burning area within this of a playing ground fire is that fire (moved or grown), meters.
const MATCH_M: f64 = 8.0;
/// Burning things with at least this much fuel come down with a crash when they burn out, kg.
pub const COLLAPSE_FUEL_KG: f32 = 150.0;
/// Burning things farther away than this are not watched for a collapse, meters.
const COLLAPSE_RANGE_M: f64 = 400.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FireKey {
    /// Burning ground: matched to the playing fire nearest to it.
    Ground,
    /// A burning thing: matched by entity.
    Object(Entity),
}

struct Fire {
    key: FireKey,
    position: DVec3,
    /// Area in flames, m².
    size: f32,
    /// How loud it is where the listener stands (for picking the loudest).
    score: f32,
}

#[derive(Default)]
pub(crate) struct FireAmbience {
    voices: Vec<Playing>,
    next_scan: f64,
    /// Big things burning: the most fuel seen while they burned and where they are.
    burning: HashMap<Entity, (f32, DVec3)>,
}

struct Playing {
    key: FireKey,
    id: VoiceId,
    position: DVec3,
}

impl FireAmbience {
    /// The playing fire that `f` continues, if any.
    fn find(&self, f: &Fire, claimed: &[bool]) -> Option<usize> {
        match f.key {
            FireKey::Object(_) => self.voices.iter().position(|v| v.key == f.key),
            FireKey::Ground => self
                .voices
                .iter()
                .enumerate()
                .filter(|(i, v)| v.key == FireKey::Ground && !claimed[*i])
                .map(|(i, v)| (i, v.position.distance(f.position)))
                .filter(|(_, d)| *d < MATCH_M)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i),
        }
    }
}

/// A fire's size as a sound source: bigger fires are bigger sources, so they stay loud
/// farther out.
fn source_radius(size: f32) -> f32 {
    1.0 + 0.5 * size.sqrt()
}

/// Area in flames of a burning object with `fuel_kg` left, m² (a 60 kg tree ≈ 9 m²).
fn object_flame_area(fuel_kg: f32) -> f32 {
    (0.6 * fuel_kg.max(0.0).powf(2.0 / 3.0)).clamp(0.3, 600.0)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_ambience(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    env: Env,
    objects: Query<(Entity, &GlobalTransform, &Combustible)>,
    time: Res<Time>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut state: Local<FireAmbience>,
) {
    let now = time.real_elapsed_secs_f64();
    if now < state.next_scan {
        return;
    }
    state.next_scan = now + SCAN_INTERVAL;
    if !audio.is_running() || !settings.fires {
        for v in state.voices.drain(..) {
            audio.stop(v.id, 1.0);
        }
        state.burning.clear();
        return;
    }
    // Have the recordings ready before the first fire.
    for p in [FIRE_BED, COLLAPSE_DEBRIS, TIMBER_CREAK] {
        recordings.get(p);
    }
    let listener = audio.listener_position();
    watch_collapses(
        &mut audio,
        &objects,
        listener,
        &mut state.burning,
        &mut recordings,
        &mut cues,
    );
    let mut fires = gather_fires(&env, &objects, listener);

    // Loudest first; a fire already playing gets a head start so two similar fires don't
    // keep swapping places.
    let none = vec![false; state.voices.len()];
    for f in &mut fires {
        if state.find(f, &none).is_some() {
            f.score *= 1.5;
        }
    }
    fires.sort_by(|a, b| b.score.total_cmp(&a.score));
    fires.truncate(FIRE_VOICES);
    fires.retain(|f| f.score > 1e-3);

    let fs = audio.sample_rate();
    let mut claimed = vec![false; state.voices.len()];
    let mut started = Vec::new();
    for f in fires {
        if let Some(i) = state.find(&f, &claimed)
            && audio.is_playing(state.voices[i].id)
        {
            claimed[i] = true;
            let v = &mut state.voices[i];
            v.position = f.position;
            audio.set_param(v.id, "size", f.size);
            audio.set_position(v.id, f.position, Vec3::ZERO);
            audio.set_last(v.id, f.position);
            continue;
        }
        let seed = audio.next_seed();
        let takes = FireTakes::gather(&mut recordings, audio.is_offline());
        let bed = recordings.loaded(FIRE_BED);
        let sound = fire_sound(fs, f.size, seed, bed.as_ref(), takes);
        let id = audio.play_boxed(
            sound,
            PlayOptions::at(f.position)
                .range(source_radius(f.size), FIRE_RANGE_M as f32 + 30.0)
                .fade_in(1.5),
        );
        if id.is_none() {
            continue;
        }
        started.push(Playing {
            key: f.key,
            id,
            position: f.position,
        });
        cues.write(AudioCue {
            voice: id,
            position: Some(f.position),
            name: "fire".into(),
            loudness: FireSound::level(f.size),
        });
    }
    // Fade out the ones that went out or got quieter than the rest.
    let mut i = 0;
    state.voices.retain(|v| {
        let keep = claimed[i];
        i += 1;
        if !keep {
            audio.stop(v.id, 2.0);
        }
        keep
    });
    state.voices.extend(started);
}

/// Big burning things that burn out (or are removed while burning) come down: play the crash.
fn watch_collapses(
    audio: &mut Audio,
    objects: &Query<(Entity, &GlobalTransform, &Combustible)>,
    listener: DVec3,
    burning: &mut HashMap<Entity, (f32, DVec3)>,
    recordings: &mut Recordings,
    cues: &mut MessageWriter<AudioCue>,
) {
    let mut fallen: Vec<(f32, DVec3)> = Vec::new();
    for (e, t, c) in objects {
        let p = t.translation();
        match c.state {
            BurnState::Burning if p.distance(listener) < COLLAPSE_RANGE_M => {
                let b = burning.entry(e).or_insert((0.0, p));
                b.0 = b.0.max(c.fuel_kg);
                b.1 = p;
            }
            BurnState::Burnt => {
                if let Some((fuel, _)) = burning.remove(&e)
                    && fuel >= COLLAPSE_FUEL_KG
                {
                    fallen.push((fuel, p));
                }
            }
            _ => {}
        }
    }
    burning.retain(|e, (fuel, p)| match objects.get(*e) {
        Ok((_, t, c)) => {
            matches!(c.state, BurnState::Burning)
                && t.translation().distance(listener) < COLLAPSE_RANGE_M * 1.2
        }
        Err(_) => {
            // Despawned while burning: it came down.
            if *fuel >= COLLAPSE_FUEL_KG {
                fallen.push((*fuel, *p));
            }
            false
        }
    });
    for (fuel, p) in fallen {
        play_collapse(audio, p, fuel, Some(&mut *recordings), cues);
    }
}

/// Play a collapse of `fuel_kg` at `p`.
pub(crate) fn play_collapse(
    audio: &mut Audio,
    p: DVec3,
    fuel_kg: f32,
    recordings: Option<&mut Recordings>,
    cues: &mut MessageWriter<AudioCue>,
) -> VoiceId {
    let seed = audio.next_seed();
    let (debris, creak) = match recordings {
        Some(r) => (r.loaded(COLLAPSE_DEBRIS), r.loaded(TIMBER_CREAK)),
        None => (None, None),
    };
    let sound = collapse_sound(
        audio.sample_rate(),
        fuel_kg,
        seed,
        debris.as_ref(),
        creak.as_ref(),
    );
    let r = (1.5 + 0.25 * fuel_kg.max(0.0).cbrt()).min(10.0);
    let id = audio.play_boxed(
        sound,
        PlayOptions::at(p)
            .range(r, COLLAPSE_RANGE_M as f32 + 100.0)
            .reverb(0.45),
    );
    if !id.is_none() {
        cues.write(AudioCue {
            voice: id,
            position: Some(p),
            name: "fire.collapse".into(),
            loudness: (0.4 * (fuel_kg / 400.0).max(0.0).powf(0.28)).min(1.0),
        });
    }
    id
}

/// Every fire within [`FIRE_RANGE_M`] of `listener`.
fn gather_fires(
    env: &Env,
    objects: &Query<(Entity, &GlobalTransform, &Combustible)>,
    listener: DVec3,
) -> Vec<Fire> {
    let mut fires = Vec::new();
    let score = |p: DVec3, size: f32| {
        let r = source_radius(size);
        FireSound::level(size) * r / (p.distance(listener) as f32).max(r)
    };

    // Burning ground: each connected burning area is one fire; big ones are split into
    // patches so a long fire front sounds from along its length.
    let grid = &env.heat.grid;
    let mut hot: HashMap<IVec2, f32> = HashMap::new();
    if grid.width > 0 && grid.height > 0 {
        let reach = DVec3::splat(FIRE_RANGE_M);
        let lo = grid.cell_at(listener - reach).max(IVec2::ZERO);
        let hi = grid
            .cell_at(listener + reach)
            .min(IVec2::new(grid.width as i32 - 1, grid.height as i32 - 1));
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let c = IVec2::new(x, y);
                if let Some(t) = grid.get(c)
                    && t >= FLAME_C
                {
                    hot.insert(c, t);
                }
            }
        }
    }
    let cell_area = (grid.cell * grid.cell) as f64;
    let mut stack = Vec::new();
    let mut component = Vec::new();
    let mut seen: std::collections::HashSet<IVec2> = std::collections::HashSet::new();
    let mut cells: Vec<IVec2> = hot.keys().copied().collect();
    cells.sort_by_key(|c| (c.y, c.x));
    for start in cells {
        if !seen.insert(start) {
            continue;
        }
        component.clear();
        stack.push(start);
        while let Some(c) = stack.pop() {
            component.push(c);
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let n = c + IVec2::new(dx, dy);
                    if hot.contains_key(&n) && seen.insert(n) {
                        stack.push(n);
                    }
                }
            }
        }
        let (min, max) = component.iter().fold(
            (IVec2::splat(i32::MAX), IVec2::splat(i32::MIN)),
            |(a, b), c| (a.min(*c), b.max(*c)),
        );
        let extent = (max - min + IVec2::ONE).max_element() as f64 * grid.cell as f64;
        // Area-weighted centre and total area per patch (one patch for a small fire).
        let mut patches: HashMap<IVec2, (f64, DVec3, f64)> = HashMap::new();
        for c in &component {
            let cc = grid.cell_center(*c);
            let key = if extent <= 2.0 * PATCH_M {
                IVec2::ZERO
            } else {
                IVec2::new(
                    (cc.x / PATCH_M).floor() as i32,
                    (cc.y / PATCH_M).floor() as i32,
                )
            };
            let w = (hot[c] / FLAME_C) as f64;
            let e = patches.entry(key).or_insert((0.0, DVec3::ZERO, 0.0));
            e.0 += cell_area;
            e.1 += DVec3::new(cc.x, 0.0, cc.y) * w;
            e.2 += w;
        }
        for (area, sum, weight) in patches.into_values() {
            let mut p = sum / weight;
            p.y = env
                .ground(DVec3::new(p.x, listener.y, p.z))
                .map(|g| g.height)
                .unwrap_or(listener.y - 1.6)
                + 0.6;
            if p.distance(listener) > FIRE_RANGE_M {
                continue;
            }
            let size = area as f32;
            fires.push(Fire {
                key: FireKey::Ground,
                position: p,
                size,
                score: score(p, size),
            });
        }
    }

    // Burning things. Smouldering ones only tick and hiss a little.
    for (e, t, c) in objects {
        let size = match c.state {
            BurnState::Burning => object_flame_area(c.fuel_kg),
            BurnState::Smoldering => 0.1,
            _ => continue,
        };
        let up = env.up(t.translation()).as_dvec3();
        let p = t.translation() + up * (c.fuel_kg.max(0.0).cbrt() * 0.35).clamp(0.3, 6.0) as f64;
        if p.distance(listener) > FIRE_RANGE_M {
            continue;
        }
        fires.push(Fire {
            key: FireKey::Object(e),
            position: p,
            size,
            score: score(p, size),
        });
    }
    fires
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bigger_fires_are_bigger_sources() {
        assert!(source_radius(1.0) < source_radius(100.0));
        assert!(object_flame_area(5.0) < object_flame_area(60.0));
        let tree = object_flame_area(60.0);
        assert!((5.0..15.0).contains(&tree), "{tree}");
        assert!(object_flame_area(1e6) <= 600.0);
    }
}
