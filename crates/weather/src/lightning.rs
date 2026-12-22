//! Lightning: strikes from storm cells, with a jagged branching bolt, a flash that lights the
//! ground and the clouds, thunder that AI can hear, and fires where it hits something dry.

use engine_core::math::{DVec2, DVec3, Rng, Vec3};
use engine_core::prelude::*;
use engine_render::PointLight;
use engine_world::physics::{PhysicsQueries, QueryFilter};
use engine_world::{
    FocusPoints, Ground, IgniteRequest, LightningStrike, NoiseEvent, SurfaceLayers, WeatherState,
    WorldImpulse,
};

use crate::sim::WeatherSim;

/// How often and how hard lightning strikes.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lightning {
    /// Flashes per minute near the player at full storm activity.
    pub flashes_per_min: f32,
    /// Share of flashes that reach the ground (the rest light up the cloud from inside).
    pub ground_share: f32,
    /// Flashes happen up to this far from the player, meters.
    pub radius_m: f32,
    /// Ground strikes can start fires where the ground isn't soaked.
    pub ignites: bool,
    /// Peak light output of a flash, lumens.
    pub flash_lumens: f32,
    /// Storm cells flash out to this far from the player, meters: a storm on the horizon
    /// flickers long before it arrives (0 or under `radius_m`: only near flashes).
    pub far_radius_m: f32,
    /// Flashes per minute between `radius_m` and `far_radius_m`, were all of that ring storm
    /// cells at full activity (under a storm about a quarter of it is; a front on its way
    /// fills a few hundredths).
    pub far_flashes_per_min: f32,
}

impl Default for Lightning {
    fn default() -> Self {
        Self {
            flashes_per_min: 7.0,
            ground_share: 0.4,
            radius_m: 6000.0,
            ignites: true,
            flash_lumens: 4.0e9,
            far_radius_m: 30_000.0,
            far_flashes_per_min: 120.0,
        }
    }
}

/// One segment of a bolt, world space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoltSegment {
    pub a: DVec3,
    pub b: DVec3,
    /// Glow width, meters.
    pub width: f32,
    /// 1 for the main channel, less for branches.
    pub brightness: f32,
}

/// A flash in progress.
#[derive(Debug, Clone)]
pub struct Bolt {
    pub segments: Vec<BoltSegment>,
    /// Center of the flash's light on the ground and things around it.
    pub light_at: DVec3,
    /// Where the flash lights the cloud from inside (the channel spreads out there).
    pub cloud_at: DVec3,
    /// The channel's two ends, from the cloud down: the line its light on the rain comes from.
    pub channel: [DVec3; 2],
    pub age_s: f32,
    pub life_s: f32,
    pub intensity: f32,
    /// Seconds after the flash of each return stroke.
    pub strokes: [f32; 4],
    pub light: Option<Entity>,
    /// Hits the ground (draws a visible channel) or only lights the cloud.
    pub ground: bool,
}

impl Bolt {
    /// Brightness now, 0..~1.5: a few return strokes that each fade in tens of milliseconds.
    pub fn brightness(&self) -> f32 {
        let mut b = 0.0f32;
        for (i, s) in self.strokes.iter().enumerate() {
            let t = self.age_s - s;
            if t >= 0.0 {
                let peak = if i == 0 { 1.0 } else { 0.75 };
                b = b.max(peak * (-t / 0.045).exp());
            }
        }
        // A faint continuing current between strokes.
        if self.age_s < self.life_s {
            b = b.max(0.08 * (1.0 - self.age_s / self.life_s));
        }
        b * self.intensity
    }
}

/// Flashes in progress, for the renderer.
#[derive(Resource, Debug, Clone, Default)]
pub struct ActiveBolts {
    pub bolts: Vec<Bolt>,
    /// Chance for the far flashes, apart from the weather's own so that looking at the
    /// horizon's storms never changes what the weather does next.
    far_rng: Option<Rng>,
}

impl ActiveBolts {
    /// The brightest flash right now: (where it lights the cloud, brightness).
    pub fn brightest(&self) -> Option<(DVec3, f32)> {
        self.bolts
            .iter()
            .map(|b| (b.cloud_at, b.brightness()))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The flash that lights the most of the sky seen from `eye` right now: (where it
    /// lights the cloud, brightness). A near flash wins over a far one of the same
    /// brightness, so a flicker on the horizon never takes the light off the cloud overhead.
    pub fn brightest_from(&self, eye: DVec3) -> Option<(DVec3, f32)> {
        const NEAR_M: f64 = 3000.0;
        self.bolts
            .iter()
            .map(|b| {
                let d = b.cloud_at.distance(eye) / NEAR_M;
                (
                    b.cloud_at,
                    b.brightness(),
                    b.brightness() as f64 / (1.0 + d * d),
                )
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(at, b, _)| (at, b))
    }
}

/// Requests from the API: strikes to the ground at a point (`.0`), flashes inside the
/// cloud over a point (`.1`), and gentle strikes to the ground at a point (`.2`): the bolt,
/// its light, its thunder and its scorch mark, but nothing thrown and nothing set alight
/// (an aimed spell's bolt, where the caster decides the harm).
#[derive(Resource, Debug, Clone, Default)]
pub struct StrikeRequests(pub Vec<DVec3>, pub Vec<DVec3>, pub Vec<DVec3>);

/// Where a strike aimed at `at` comes down: the tallest thing under the cloud there (`base_m`
/// over the ground), or the ground itself.
pub(crate) fn landing(
    at: DVec3,
    base_m: f64,
    ground: &Ground,
    physics: Option<&PhysicsQueries>,
) -> DVec3 {
    let ground_y = ground.height(at).unwrap_or(0.0);
    let top = DVec3::new(at.x, ground_y + base_m, at.z);
    // Lightning finds the tallest thing under it.
    physics
        .and_then(|q| {
            q.raycast(
                top - DVec3::Y * 1.0,
                Vec3::NEG_Y,
                base_m as f32 + 50.0,
                &QueryFilter::default(),
            )
        })
        .map(|h| h.point)
        .unwrap_or(DVec3::new(at.x, ground_y, at.z))
}

/// The cloud base a strike leaves from, meters over the ground.
pub(crate) fn strike_base_m(state: &WeatherState) -> f64 {
    state.cloud_base_m.max(300.0) as f64
}

/// How far round a ground strike the ground is charred, meters.
const SCORCH_RADIUS_M: f64 = 1.6;

/// Chars the ground where a bolt came down on it (not where it hit a roof or a tree top).
fn scorch_ground(surface: &mut SurfaceLayers, ground: &Ground, hit: DVec3) {
    let on_ground = ground.height(hit).is_some_and(|y| (hit.y - y).abs() < 0.75);
    if !on_ground {
        return;
    }
    for dz in -2..=2 {
        for dx in -2..=2 {
            let off = DVec3::new(dx as f64, 0.0, dz as f64);
            let share = (1.0 - off.length() / SCORCH_RADIUS_M).clamp(0.0, 1.0) as f32;
            if share > 0.0 {
                surface.modify(hit + off, |c| c.scorch = c.scorch.max(0.9 * share.sqrt()));
            }
        }
    }
}

/// Share of the far flashes that reach the ground against the near ones': from afar most of
/// what shows is the cells lighting up from inside.
const FAR_GROUND_SHARE: f32 = 0.5;

/// How far thunder is heard, meters: flashes past it send no [`LightningStrike`].
const THUNDER_HEARD_M: f64 = 16_000.0;

/// Points of [`LightningStrike::path`] the drawn channel passes through exactly (`2^4`
/// stretches), so thunder rolls along the bolt you see.
const BOLT_ANCHORS: u32 = 4;
/// Halvings of each stretch between anchors: a few meters per drawn segment. Real channels
/// run straight for meters and then turn sharply; finer halving made them curl like string.
const BOLT_SUBDIVISIONS: u32 = 4;
/// Sideways reach of each midpoint as a fraction of its segment's length. Real channels
/// turn by tens of degrees every few meters and meander over hundreds; the shared path is
/// smoother (it only needs to be right for sound).
const BOLT_ROUGHNESS: f64 = 0.3;

/// The bolt for a strike: a channel jagged at every scale through the strike's shared path,
/// with dim branches forking off it, most of them high up where the leader spread out
/// looking for the ground.
pub fn build_bolt(strike: &LightningStrike, rng: &mut Rng) -> Vec<BoltSegment> {
    let anchors = strike.path(BOLT_ANCHORS);
    let mut points = vec![anchors[0]];
    for w in anchors.windows(2) {
        points.extend(
            jagged(w[0], w[1], BOLT_SUBDIVISIONS, rng)
                .into_iter()
                .skip(1),
        );
    }
    let n = (points.len() - 1) as f32;
    let mut out = Vec::new();
    for (i, w) in points.windows(2).enumerate() {
        out.push(BoltSegment {
            a: w[0],
            b: w[1],
            width: 0.6,
            brightness: 1.0,
        });
        let high = 1.0 - i as f32 / n;
        branch(
            w[1],
            strike.to.y,
            0.6,
            0.15,
            0.1 * (0.3 + 0.7 * high),
            rng,
            &mut out,
            0,
        );
    }
    out
}

/// A polyline of `2^depth` segments from `a` to `b` by midpoint displacement.
fn jagged(a: DVec3, b: DVec3, depth: u32, rng: &mut Rng) -> Vec<DVec3> {
    let mut points = vec![a, b];
    for _ in 0..depth {
        let mut next = Vec::with_capacity(points.len() * 2);
        for w in points.windows(2) {
            let d = w[1] - w[0];
            let axis = d.normalize_or_zero();
            let side = DVec3::new(
                rng.range(-1.0, 1.0) as f64,
                rng.range(-1.0, 1.0) as f64,
                rng.range(-1.0, 1.0) as f64,
            );
            let side = side - axis * side.dot(axis);
            next.push(w[0]);
            next.push((w[0] + w[1]) * 0.5 + side * d.length() * BOLT_ROUGHNESS);
        }
        next.push(*points.last().unwrap());
        points = next;
    }
    points
}

/// Maybe fork a branch off a channel at `start`: it heads down and out, thins and fades,
/// and may fork again.
#[allow(clippy::too_many_arguments)]
fn branch(
    start: DVec3,
    bottom_y: f64,
    width: f32,
    brightness: f32,
    chance: f32,
    rng: &mut Rng,
    out: &mut Vec<BoltSegment>,
    level: u32,
) {
    if level >= 3 || !rng.chance(chance) {
        return;
    }
    let remaining = (start.y - bottom_y).max(10.0);
    let dir = DVec3::new(
        rng.range(-1.2, 1.2) as f64,
        -1.0,
        rng.range(-1.2, 1.2) as f64,
    )
    .normalize();
    let len = remaining * rng.range(0.15, 0.5) as f64;
    // About five meters per segment, like the main channel.
    let depth = ((len / 5.0).log2().round() as u32).clamp(2, 6);
    let points = jagged(start, start + dir * len, depth, rng);
    let n = (points.len() - 1) as f32;
    let width = width * 0.5;
    for (i, w) in points.windows(2).enumerate() {
        let fade = 1.0 - 0.7 * i as f32 / n;
        out.push(BoltSegment {
            a: w[0],
            b: w[1],
            width,
            brightness: brightness * fade,
        });
        branch(
            w[1],
            bottom_y,
            width,
            brightness * fade * 0.5,
            0.02,
            rng,
            out,
            level + 1,
        );
    }
}

/// FixedUpdate: decide on new flashes, age the old ones, light them.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lightning_system(
    mut commands: Commands,
    time: Res<Time>,
    params: Res<Lightning>,
    state: Res<WeatherState>,
    mut sim: ResMut<WeatherSim>,
    focus: Res<FocusPoints>,
    ground: Res<Ground>,
    physics: Option<Res<PhysicsQueries>>,
    mut surface: ResMut<SurfaceLayers>,
    mut requests: ResMut<StrikeRequests>,
    mut bolts: ResMut<ActiveBolts>,
    mut lights: Query<&mut PointLight>,
    mut strikes: MessageWriter<LightningStrike>,
    mut ignite: MessageWriter<IgniteRequest>,
    mut noise: MessageWriter<NoiseEvent>,
    mut impulses: MessageWriter<WorldImpulse>,
) {
    let dt = time.delta_secs();
    let focus = focus.primary();

    // Age and light the flashes in progress.
    bolts.bolts.retain_mut(|bolt| {
        bolt.age_s += dt;
        let alive = bolt.age_s < bolt.life_s;
        if let Some(e) = bolt.light {
            if alive {
                if let Ok(mut light) = lights.get_mut(e) {
                    light.intensity_lm = params.flash_lumens * bolt.brightness();
                }
            } else {
                commands.entity(e).despawn();
            }
        }
        alive
    });

    // New flashes: Poisson process scaled by storm activity near the player.
    // (where, to the ground, with its force: throws things and may start a fire)
    let mut targets: Vec<(DVec3, bool, bool)> =
        requests.0.drain(..).map(|p| (p, true, true)).collect();
    targets.extend(requests.1.drain(..).map(|p| (p, false, true)));
    targets.extend(requests.2.drain(..).map(|p| (p, true, false)));
    let activity = state.storm.max(sim.local_regime.storm * 0.5);
    if activity > 0.01 && dt > 0.0 {
        let rate = params.flashes_per_min / 60.0 * activity;
        let chance = 1.0 - (-rate * dt).exp();
        if sim.rng.f32() < chance {
            // Find a stormy spot near the player (storm cells are where it strikes).
            for _ in 0..8 {
                let r = params.radius_m * sim.rng.f32().sqrt();
                let a = sim.rng.f32() * std::f32::consts::TAU;
                let p = DVec2::new(focus.x, focus.z)
                    + DVec2::new(a.cos() as f64, a.sin() as f64) * r as f64;
                if sim.rng.f32() < sim.cell_at(p).storm.max(0.05) {
                    let to_ground = sim.rng.f32() < params.ground_share;
                    targets.push((DVec3::new(p.x, 0.0, p.y), to_ground, true));
                    break;
                }
            }
        }
    }

    // Far cells: one spot of the ring past the near flashes is looked at each step and
    // flashes by the storm there, so the ring's flashes follow its storm cells.
    if dt > 0.0 && params.far_radius_m > params.radius_m {
        let seed = sim.seed ^ 0xF1A5_4FA2;
        let rng = bolts.far_rng.get_or_insert_with(|| Rng::new(seed));
        let (near, far) = (params.radius_m.max(0.0), params.far_radius_m);
        let r = (near * near + (far * far - near * near) * rng.f32()).sqrt();
        let a = rng.f32() * std::f32::consts::TAU;
        let p =
            DVec2::new(focus.x, focus.z) + DVec2::new(a.cos() as f64, a.sin() as f64) * r as f64;
        let rate = params.far_flashes_per_min / 60.0 * sim.cell_at(p).storm;
        if rng.f32() < 1.0 - (-rate * dt).exp() {
            let to_ground = rng.f32() < params.ground_share * FAR_GROUND_SHARE;
            targets.push((DVec3::new(p.x, 0.0, p.y), to_ground, true));
        }
    }

    for (at, to_ground, force) in targets {
        let base = strike_base_m(&state);
        // A flash too far to light anything here: no lamp for it, and its channel inside
        // the cloud runs higher up the tower, where it shows from the side.
        let away = DVec2::new(at.x - focus.x, at.z - focus.z).length();
        let far = away > params.radius_m as f64 * 1.5;
        let ground_y = ground.height(at).unwrap_or(0.0);
        let top = DVec3::new(at.x, ground_y + base, at.z);
        let hit = landing(at, base, &ground, physics.as_deref());
        let fork_seed = sim.time_s.to_bits();
        let mut rng = match (far, bolts.far_rng.as_mut()) {
            (true, Some(far_rng)) => far_rng.fork(fork_seed),
            _ => sim.rng.fork(fork_seed),
        };
        let intensity = rng.range(0.6, 1.4);
        // The channel runs on inside the cloud a few hundred meters above the base.
        let reach = if far && !to_ground { 3500.0 } else { 900.0 };
        let inside = top + DVec3::Y * rng.range(200.0, reach) as f64;
        let strike = LightningStrike {
            from: top,
            to: if to_ground { hit } else { inside },
            peak_current_ka: 30.0 * intensity,
            cloud_to_ground: to_ground,
            seed: rng.next_u64(),
        };
        let (segments, light_at, ground_hit) = if to_ground {
            (
                build_bolt(&strike, &mut rng),
                hit.lerp(top, 0.25),
                Some(hit),
            )
        } else {
            (Vec::new(), inside, None)
        };
        let strokes = [
            0.0,
            rng.range(0.04, 0.09),
            rng.range(0.1, 0.2),
            if rng.chance(0.5) {
                rng.range(0.22, 0.4)
            } else {
                0.0
            },
        ];
        let light = (!far).then(|| {
            commands
                .spawn((
                    Transform::from_translation(light_at),
                    PointLight {
                        color: [0.75, 0.82, 1.0],
                        // The first stroke is at its brightest as it strikes.
                        intensity_lm: params.flash_lumens * intensity,
                        range: 9000.0,
                        radius: 30.0,
                    },
                ))
                .id()
        });
        bolts.bolts.push(Bolt {
            segments,
            light_at,
            cloud_at: inside,
            channel: [top, if to_ground { hit } else { inside }],
            age_s: 0.0,
            life_s: 0.55,
            intensity,
            strokes,
            light,
            ground: ground_hit.is_some(),
        });
        // Thunder carries about this far; past it a flash is silent sheet lightning.
        if away < THUNDER_HEARD_M {
            strikes.write(strike);
        }
        if far {
            // Nothing of the game is out there to hear it, be thrown or catch fire.
            continue;
        }
        noise.write(NoiseEvent {
            position: light_at,
            radius: 9000.0,
            source: None,
        });
        let Some(h) = ground_hit else { continue };
        scorch_ground(&mut surface, &ground, h);
        if force {
            impulses.write(WorldImpulse {
                center: h,
                radius: 14.0,
                strength: 18.0,
                energy_j: 5.0e5,
                heat_c: 0.0,
                source: None,
            });
            let soaked = surface.sample(h).wetness > 0.6 || state.precipitation_mm_h > 15.0;
            if params.ignites && !soaked {
                ignite.write(IgniteRequest {
                    position: h,
                    radius: 1.5,
                    temperature_c: 2500.0,
                    source: None,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bolt_reaches_the_ground_and_branches() {
        let mut rng = Rng::new(3);
        let top = DVec3::new(0.0, 1200.0, 0.0);
        let bottom = DVec3::ZERO;
        let strike = LightningStrike {
            from: top,
            to: bottom,
            peak_current_ka: 30.0,
            cloud_to_ground: true,
            seed: 11,
        };
        let segs = build_bolt(&strike, &mut rng);
        let main: Vec<_> = segs.iter().filter(|s| s.brightness == 1.0).collect();
        assert_eq!(main.len(), 1 << (BOLT_ANCHORS + BOLT_SUBDIVISIONS));
        assert!((main[0].a - top).length() < 1e-6);
        assert!((main.last().unwrap().b - bottom).length() < 1e-6);
        // The channel runs through the shared path, so thunder rolls along the same bolt.
        let step = 1 << BOLT_SUBDIVISIONS;
        for (k, p) in strike
            .path(BOLT_ANCHORS)
            .iter()
            .enumerate()
            .take(1 << BOLT_ANCHORS)
        {
            assert_eq!(main[k * step].a, *p);
        }
        // Branches: several, dimmer than the channel, mostly from its upper half.
        let branches: Vec<_> = segs.iter().filter(|s| s.brightness < 1.0).collect();
        assert!(
            (100..5000).contains(&branches.len()),
            "{} branch segments",
            branches.len()
        );
        assert!(branches.iter().all(|s| s.brightness <= 0.15));
        let high = branches.iter().filter(|s| s.a.y > 600.0).count();
        assert!(
            high * 2 > branches.len(),
            "{high} of {} high up",
            branches.len()
        );
    }

    #[test]
    fn flash_flickers_and_fades() {
        let mut bolt = Bolt {
            segments: Vec::new(),
            light_at: DVec3::ZERO,
            cloud_at: DVec3::ZERO,
            channel: [DVec3::ZERO; 2],
            age_s: 0.0,
            life_s: 0.5,
            intensity: 1.0,
            strokes: [0.0, 0.06, 0.15, 0.0],
            light: None,
            ground: true,
        };
        let first = bolt.brightness();
        bolt.age_s = 0.04;
        let dim = bolt.brightness();
        bolt.age_s = 0.065;
        let restrike = bolt.brightness();
        assert!(
            first > 0.9 && dim < 0.5 && restrike > 0.6,
            "{first} {dim} {restrike}"
        );
        bolt.age_s = 0.49;
        assert!(bolt.brightness() < 0.1);
    }
}
