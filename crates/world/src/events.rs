//! World events: how one system tells every other system that something physical happened.
//!
//! Gameplay, physics and AI write these; simulations react to them without knowing who sent
//! them. A gunshot writes one [`ProjectileTrace`]: smoke parts around the bullet path, audio
//! plays a whiz, AI hears it, water splashes where it crosses the surface.

use engine_core::math::{DVec3, Quat, Vec3};
use engine_core::prelude::*;

use crate::physical::SurfaceId;

/// A projectile (bullet, arrow, spell bolt) traveled from `from` to `to` this step.
#[derive(Message, Debug, Clone, Copy)]
pub struct ProjectileTrace {
    pub from: DVec3,
    pub to: DVec3,
    /// Radius of influence on smoke/foliage, meters.
    pub radius: f32,
    /// Speed, m/s.
    pub speed: f32,
    pub shooter: Option<Entity>,
}

/// A pressure impulse: explosions, shockwaves, heavy landings, magic blasts.
///
/// An explosion ([`WorldImpulse::is_explosion`]) is loud: whoever writes it also writes the
/// [`NoiseEvent`] from [`WorldImpulse::noise`], so AI hears every blast the same way.
#[derive(Message, Debug, Clone, Copy)]
pub struct WorldImpulse {
    pub center: DVec3,
    pub radius: f32,
    /// Peak air velocity at the center, m/s (drives wind, smoke, foliage, particles).
    pub strength: f32,
    /// Energy for destruction, joules (0 = none).
    pub energy_j: f32,
    /// Heat added at the center, °C (0 = none; > 300 can ignite flammables).
    pub heat_c: f32,
    pub source: Option<Entity>,
}

impl WorldImpulse {
    /// Energy whose blast is heard [`Self::BLAST_HEARD_M`] away (a fuel barrel), joules.
    pub const BLAST_REFERENCE_J: f32 = 250_000.0;
    /// How far a [`Self::BLAST_REFERENCE_J`] blast is heard, meters.
    pub const BLAST_HEARD_M: f32 = 150.0;

    /// Destructive or hot enough to count as an explosion (`energy_j > 0` or `heat_c > 300`).
    pub fn is_explosion(&self) -> bool {
        self.energy_j > 0.0 || self.heat_c > 300.0
    }

    /// The noise an explosion makes at `center`, or `None` for a plain shockwave or landing.
    /// Heard 150 m × cbrt(energy / 250 kJ) away, clamped to 40..400 m.
    pub fn noise(&self) -> Option<NoiseEvent> {
        self.is_explosion().then(|| NoiseEvent {
            position: self.center,
            radius: (Self::BLAST_HEARD_M
                * (self.energy_j.max(0.0) / Self::BLAST_REFERENCE_J).cbrt())
            .clamp(40.0, 400.0),
            source: self.source,
        })
    }
}

/// Something touched the ground with weight: feet, paws, wheels, bodies.
/// Terrain deforms (mud, snow, sand), grass bends, audio plays a footstep, VFX kicks dust.
#[derive(Message, Debug, Clone, Copy)]
pub struct GroundContact {
    pub position: DVec3,
    /// Contact normal (usually ground up).
    pub normal: Vec3,
    /// Footprint/contact size (width, length), meters.
    pub size: [f32; 2],
    /// Heading of the contact's long axis about +Y, radians: the toe, or the direction of
    /// travel, points along `Quat::from_rotation_y(yaw) * Vec3::NEG_Z`, so yaw 0 faces −Z like
    /// `Transform::forward()`. Write it with [`GroundContact::yaw_of`]; read it with
    /// [`GroundContact::forward`].
    pub yaw: f32,
    /// Weight on this contact, kg.
    pub load_kg: f32,
    /// Horizontal speed, m/s (skids, splashes).
    pub speed: f32,
    pub kind: ContactKind,
    /// Surface if known; otherwise receivers query the ground.
    pub surface: Option<SurfaceId>,
    pub entity: Option<Entity>,
}

impl GroundContact {
    /// The [`yaw`](Self::yaw) of a contact whose toe or travel points along `forward` (any
    /// length; only its horizontal part counts).
    pub fn yaw_of(forward: Vec3) -> f32 {
        (-forward.x).atan2(-forward.z)
    }

    /// Unit horizontal direction of the toe or travel.
    pub fn forward(&self) -> Vec3 {
        Quat::from_rotation_y(self.yaw) * Vec3::NEG_Z
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContactKind {
    #[default]
    Foot,
    Paw,
    Hoof,
    Wheel,
    Track,
    Body,
}

/// Request to ignite at a point (spells, lightning, sparks, explosions).
#[derive(Message, Debug, Clone, Copy)]
pub struct IgniteRequest {
    pub position: DVec3,
    pub radius: f32,
    /// Flame temperature, °C.
    pub temperature_c: f32,
    pub source: Option<Entity>,
}

/// Water (or anything that quenches fire) landing on a spot: a thrown bucket, a water spell, a
/// pump's jet, a splash from a boat. The fire module reads it (cools and wets what burns there,
/// steam); particles and audio may (splash, hiss); AI may (a fire being fought).
#[derive(Message, Debug, Clone, Copy)]
pub struct Douse {
    /// Where it lands, world meters.
    pub at: DVec3,
    /// How wide it spreads where it lands, meters (a thrown bucket about 1).
    pub radius: f32,
    /// Water, kg (a bucket 8 to 12).
    pub water_kg: f32,
    /// How it was going when it landed, m/s.
    pub velocity: Vec3,
    pub source: Option<Entity>,
}

/// Freeze open water into walkable ice around `center` for `secs` (a negative `secs`
/// thaws it now). Water implements it; spells and cold snaps send it.
#[derive(Message, Debug, Clone, Copy)]
pub struct FreezeRequest {
    pub center: DVec3,
    pub radius_m: f32,
    pub secs: f32,
    pub source: Option<Entity>,
}

/// Speed plants up (`amount` > 0) or wither them (< 0) within `radius_m` over `secs`.
/// Foliage implements it; spells (life, blight) and NPCs (a druid) send it.
#[derive(Message, Debug, Clone, Copy)]
pub struct GrowthPulse {
    pub center: DVec3,
    pub radius_m: f32,
    pub amount: f32,
    pub secs: f32,
    pub source: Option<Entity>,
}

/// What a [`MindEffect`] does to a mind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MindKind {
    /// Flee from the source.
    #[default]
    Fear,
    /// Drop aggression.
    Calm,
    /// Unseen by perception.
    Veil,
    /// Fight for the side `side` (a `Faction` id): its foes become the target's foes, its
    /// members its friends, until the effect ends.
    Command { side: u32 },
    /// Attack whoever is nearest, friend or foe.
    Frenzy,
    /// Fall asleep where it stands (sleeping smoke, a drugged cup, a spell): drop what it is
    /// doing and lie down, deaf and blind to anything below a shout, until the time runs out
    /// or any damage wakes it. NPC AI lies the body down and wakes it with its own animations.
    Sleep,
}

/// Act on a mind for `secs`. NPC AI implements it; spells send it.
#[derive(Message, Debug, Clone, Copy)]
pub struct MindEffect {
    pub target: Entity,
    pub kind: MindKind,
    pub secs: f32,
    pub source: Option<Entity>,
}

/// A body's health reached zero. Written once by whichever module owns that body's health
/// (NPC AI, magic, the player controller, destruction for breakables); read by anyone who
/// reacts to deaths (kill feeds, squadmates, on-kill spells, death sounds). `DamageEvent`
/// carries damage and never says a body died.
#[derive(Message, Debug, Clone, Copy)]
pub struct Died {
    pub entity: Entity,
    pub killer: Option<Entity>,
    pub cause: DamageKind,
    pub point: DVec3,
}

/// Something happened that a story may care about: an item taken, something crafted, a crime
/// seen, a place entered, a deal made. Modules say so without knowing quests exist; the
/// scripting module starts and advances quests from them (Skyrim's story manager events).
/// Deaths are [`Died`].
#[derive(Message, Debug, Clone, PartialEq, Default)]
pub struct StoryEvent {
    /// What happened: "take", "craft", "crime", "enter", "leave", "buy", "sell", "learn",
    /// "talk", "use", or a game's own word.
    pub kind: String,
    /// Who did it (usually the player).
    pub actor: Option<Entity>,
    /// Whom or what it was done to (the shopkeeper, the chest, the victim).
    pub target: Option<Entity>,
    /// The item or record involved, by record id ("item.iron_sword"); empty if none.
    pub item: String,
    /// Where, by room or place name ("valley.inn.taproom"); empty if nowhere in particular.
    pub place: String,
    /// How many or how much (items taken, coins paid, a crime's bounty).
    pub amount: f64,
}

/// Damage dealt to an entity. Health, destruction and AI all read this.
#[derive(Message, Debug, Clone)]
pub struct DamageEvent {
    pub target: Entity,
    pub amount: f32,
    pub kind: DamageKind,
    pub point: DVec3,
    /// Push applied at the point, N·s.
    pub impulse: Vec3,
    pub source: Option<Entity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DamageKind {
    #[default]
    Blunt,
    Slash,
    Pierce,
    Ballistic,
    Explosive,
    Fire,
    Cold,
    Magic,
    Fall,
    /// Damage over time from a wound that is already there (bleeding): lowers health only.
    /// Readers never flinch, stagger, knock back, mark or alarm on it; the wound's own blow
    /// did that when it landed.
    Bleed,
}

/// A sound that AI can hear (separate from what the audio engine plays).
#[derive(Message, Debug, Clone, Copy)]
pub struct NoiseEvent {
    pub position: DVec3,
    /// Audible radius, meters.
    pub radius: f32,
    pub source: Option<Entity>,
}

/// An animal calling out: a wolf's howl, a guard dog's bark, a sheep bleating in a raid. The
/// AI module writes it (beside the [`NoiseEvent`] AI hears); audio voices it.
#[derive(Message, Debug, Clone)]
pub struct AnimalCall {
    pub entity: Entity,
    /// Where it calls from, world meters (audio places the voice here if the animal is gone).
    pub position: DVec3,
    /// "wolf", "dog", "sheep", "deer", "boar", "rabbit", "horse", "bear", ...
    pub species: String,
    /// "howl", "bark", "growl", "whine", "yelp", "bleat", "snort", "grunt", "squeal",
    /// "whinny", "huff", "jaw_pop", ...
    pub call: String,
    /// 0 calm .. 1 frantic (a dog's alarm, a sheep in a raid).
    pub urgency: f32,
}

/// Something broke the water surface: an object falling in, a bullet, a footstep or wheel in
/// shallow water, a boat's bow wave, a breaching whale. The water module writes it; particles
/// (spray), audio (splash sound) and AI read it.
#[derive(Message, Debug, Clone, Copy)]
pub struct WaterSplash {
    /// Where on the surface, world meters.
    pub position: DVec3,
    /// Velocity of the object relative to the water, m/s (negative y = going in).
    pub velocity: Vec3,
    /// Size of the disturbance, meters.
    pub radius: f32,
    /// Water thrown up, kg (spray amount, sound loudness).
    pub mass_kg: f32,
    pub source: Option<Entity>,
}

/// Something pushed the water at its surface without being a footstep or the water module's
/// own interactor: cloth, ropes and hair crossing the surface, a dragged net, a paddle. The
/// water module turns these into rings and wakes and, when one is fast enough, writes a
/// [`WaterSplash`] for it, so spray, sound and AI follow. Send a few per object per step
/// (batch nearby contacts into one with a larger `radius`), not one per particle.
#[derive(Message, Debug, Clone, Copy)]
pub struct WaterDisturbance {
    /// Where on the surface, world meters.
    pub position: DVec3,
    /// Velocity of what pushed relative to the water, m/s (negative y = going in).
    pub velocity: Vec3,
    /// Size of the pushed patch, meters.
    pub radius: f32,
    /// Mass that pushed this step, kg (how big the rings get).
    pub mass_kg: f32,
    pub source: Option<Entity>,
}

/// Water pouring from a spout, drain, flume or outfall onto water or ground below, while it
/// pours. The water module writes one every 0.3 to 0.5 s for each pouring outfall near the
/// camera; audio holds a pour or trickle sound per `source`, scaled by flow and drop. Nothing
/// draws it (an outfall draws its own stream).
#[derive(Message, Debug, Clone, Copy)]
pub struct WaterPour {
    /// Where the stream lands, world meters.
    pub position: DVec3,
    /// Flow, liters per second.
    pub flow_l_s: f32,
    /// How far the stream falls, meters.
    pub drop_m: f32,
    /// The outfall pouring (one held sound per source).
    pub source: Option<Entity>,
}

/// Smoke or gas released into the air (fires, explosions, exhausts, smoke grenades).
/// The smoke module turns these into volumetric smoke; particles may add soot.
#[derive(Message, Debug, Clone, Copy)]
pub struct SmokeEmission {
    pub position: DVec3,
    /// Initial velocity of the released gas, m/s.
    pub velocity: Vec3,
    /// Source radius, meters.
    pub radius: f32,
    /// Mass released this step, kg (a campfire ≈ 0.002 kg/s, a smoke grenade ≈ 0.05 kg/s).
    pub mass_kg: f32,
    /// Gas temperature, °C (hot smoke rises).
    pub temperature_c: f32,
    /// 0 = white steam .. 1 = black soot.
    pub darkness: f32,
}

/// Lightning struck. The weather module writes it when a storm decides on a strike; rendering
/// and particles draw the bolt and flash, fire may ignite where a cloud-to-ground strike lands
/// (it still sends its own [`IgniteRequest`] if it wants one), and audio rolls thunder along the
/// channel, each part arriving `distance / 343 m/s` late.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub struct LightningStrike {
    /// Where the channel leaves the cloud, world meters.
    pub from: DVec3,
    /// Where it ends: the ground strike point (cloud-to-ground) or inside the cloud.
    pub to: DVec3,
    /// Peak current, kA (a typical cloud-to-ground stroke is 10 to 50, rarely over 200).
    pub peak_current_ka: f32,
    /// Reaches the ground (true) or stays in or between clouds (false).
    pub cloud_to_ground: bool,
    /// Picks the channel's zigzag: everyone calling [`LightningStrike::path`] gets the same bolt.
    pub seed: u64,
}

/// Highest `detail` [`LightningStrike::path`] accepts (4097 points).
pub const LIGHTNING_MAX_DETAIL: u32 = 12;

impl LightningStrike {
    /// How far each midpoint may move sideways, as a fraction of its segment's length.
    const ROUGHNESS: f64 = 0.12;

    /// The channel as `2^detail + 1` points from `from` to `to` (`detail` is capped at
    /// [`LIGHTNING_MAX_DETAIL`]). The same strike always gives the same points, and a coarser
    /// path is every other point of a finer one, so the bolt the renderer draws at detail 10
    /// and the thunder audio rolls along at detail 5 line up. Points only move sideways, so
    /// point `i` sits `i / 2^detail` of the way along the line from `from` to `to`.
    pub fn path(&self, detail: u32) -> Vec<DVec3> {
        let detail = detail.min(LIGHTNING_MAX_DETAIL);
        let n = 1usize << detail;
        let mut points = vec![self.from; n + 1];
        points[n] = self.to;
        let Some(axis) = (self.to - self.from).try_normalize() else {
            return points;
        };
        let (side, other_side) = axis.any_orthonormal_pair();
        // Key each point by where it sits on the finest path, so detail levels agree.
        let finest = LIGHTNING_MAX_DETAIL - detail;
        let mut step = n;
        while step > 1 {
            let half = step / 2;
            for i in (half..n).step_by(step) {
                let (a, b) = (points[i - half], points[i + half]);
                let key = ((i as u64) << finest).wrapping_mul(2) ^ self.seed.rotate_left(17);
                let x = unit_noise(key);
                let y = unit_noise(key ^ 0x5851_f42d_4c95_7f2d);
                let reach = a.distance(b) * Self::ROUGHNESS;
                points[i] = (a + b) * 0.5 + (side * x + other_side * y) * reach;
            }
            step = half;
        }
        points
    }
}

/// A value in -1..1 from a key (splitmix64).
fn unit_noise(key: u64) -> f64 {
    let mut z = key.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
}

/// An attack is starting (telegraph). Sent by players and NPCs before the hit lands, so
/// defenders can block or dodge, cameras and time dilation can react (cinematic slow
/// motion), and audio/VFX can cue the swing.
#[derive(Message, Debug, Clone, Copy)]
pub struct AttackEvent {
    pub attacker: Entity,
    pub target: Option<Entity>,
    /// Seconds (world time) until the hit lands.
    pub windup_secs: f32,
    /// Reach of the attack, meters.
    pub reach: f32,
    pub kind: AttackKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AttackKind {
    #[default]
    Melee,
    Ranged,
    Spell,
    /// A gap-closing dash attack.
    Dash,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contact_yaw_follows_the_transform_convention() {
        let contact = |yaw| GroundContact {
            position: DVec3::ZERO,
            normal: Vec3::Y,
            size: [0.1, 0.28],
            yaw,
            load_kg: 70.0,
            speed: 1.4,
            kind: ContactKind::Foot,
            surface: None,
            entity: None,
        };
        assert_eq!(GroundContact::yaw_of(Vec3::NEG_Z), 0.0);
        for dir in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::new(0.6, -0.3, -0.8)] {
            let yaw = GroundContact::yaw_of(dir);
            let flat = Vec3::new(dir.x, 0.0, dir.z).normalize();
            assert!(contact(yaw).forward().distance(flat) < 1e-6, "{dir}");
            // The same heading a transform turned by that yaw looks along.
            let look = Quat::from_rotation_y(yaw) * Vec3::NEG_Z;
            assert!(look.distance(flat) < 1e-6, "{dir}");
        }
    }

    fn strike(seed: u64) -> LightningStrike {
        LightningStrike {
            from: DVec3::new(120.0, 2400.0, -80.0),
            to: DVec3::new(-300.0, 3.0, 450.0),
            peak_current_ka: 30.0,
            cloud_to_ground: true,
            seed,
        }
    }

    #[test]
    fn a_strike_always_draws_the_same_bolt() {
        let s = strike(7);
        assert_eq!(s.path(9), s.path(9));
        assert_ne!(s.path(9), strike(8).path(9));
        let path = s.path(9);
        assert_eq!(path.len(), 513);
        assert_eq!(path[0], s.from);
        assert_eq!(path[512], s.to);
        assert_eq!(s.path(40).len(), (1 << LIGHTNING_MAX_DETAIL) + 1);
    }

    #[test]
    fn coarse_paths_are_every_other_point_of_fine_ones() {
        let s = strike(42);
        let fine = s.path(10);
        let coarse = s.path(5);
        for (i, p) in coarse.iter().enumerate() {
            assert_eq!(*p, fine[i << 5], "point {i}");
        }
    }

    #[test]
    fn the_bolt_zigzags_sideways_but_keeps_going() {
        let s = strike(3);
        let path = s.path(10);
        let line = s.to - s.from;
        let length = line.length();
        let axis = line / length;
        let n = path.len() - 1;
        let mut traveled = 0.0;
        for (i, p) in path.iter().enumerate() {
            let along = (*p - s.from).dot(axis);
            assert!(
                (along - length * i as f64 / n as f64).abs() < 1e-6,
                "point {i}"
            );
            let sideways = (*p - s.from - axis * along).length();
            assert!(
                sideways < 0.4 * length,
                "point {i} is {sideways} m off the line"
            );
            if i > 0 {
                traveled += p.distance(path[i - 1]);
            }
        }
        // Real channels are tortuous: noticeably longer than the straight line.
        assert!(traveled > 1.2 * length, "{traveled} vs {length}");
        let widest = path
            .iter()
            .map(|p| (*p - s.from - axis * (*p - s.from).dot(axis)).length())
            .fold(0.0, f64::max);
        assert!(widest > 0.02 * length, "{widest}");
    }

    #[test]
    fn a_zero_length_strike_is_a_point() {
        let s = LightningStrike {
            to: DVec3::new(120.0, 2400.0, -80.0),
            ..strike(1)
        };
        assert!(s.path(4).iter().all(|p| *p == s.from));
    }

    #[test]
    fn blasts_are_heard_by_their_energy() {
        let blast = |energy_j: f32, heat_c: f32| WorldImpulse {
            center: DVec3::new(5.0, 1.0, -3.0),
            radius: 6.0,
            strength: 40.0,
            energy_j,
            heat_c,
            source: None,
        };
        let barrel = blast(250_000.0, 900.0).noise().unwrap();
        assert!((barrel.radius - 150.0).abs() < 0.01);
        assert_eq!(barrel.position, DVec3::new(5.0, 1.0, -3.0));
        assert_eq!(blast(1.0e12, 0.0).noise().unwrap().radius, 400.0);
        // A fireball with no blast energy is still heard nearby.
        assert_eq!(blast(0.0, 500.0).noise().unwrap().radius, 40.0);
        // A heavy landing's shockwave is not an explosion.
        assert!(blast(0.0, 0.0).noise().is_none());
    }
}
