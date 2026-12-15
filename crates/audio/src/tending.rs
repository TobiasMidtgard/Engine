//! Hurts tended and gear worn (the RPG's `wounds.rs`, Animation's `tend.rs`): wounds dressed
//! and splinted, a healer's hands, a limb grown back, gear battered, broken and mended.
//!
//! * **A wound dressed** (story `wound_dressed`): a strip of linen torn off, wound round and
//!   round the hurt, a knot pulled tight and a breath hissed in through the teeth.
//! * **A splint** (trigger `splint`, or story `splinted` when no trigger came): the sticks
//!   clacked into place along the shin, the binding wound round, two hard pulls with a groan.
//! * **A healer's hands** (trigger `lay_hands` on the healer; story `healed` on the patient):
//!   a soft bright shimmer gathering under the palms and blooming as they press; the healed
//!   one lets a long breath of relief go.
//! * **A limb grown back** (story `limb_regrown`): a wet creaking and the bone knitting with a
//!   crack, a gasp.
//! * **Gear battered** (story `gear_worn`): a blade's edge pings dull, a bowstave creaks, a
//!   strap or a plate groans under the strain.
//! * **Gear broken** (story `gear_broke`): a blade snaps with a crack and the piece rings on
//!   the ground, a bow's string snaps, a strap tears and the piece falls off (a clank for
//!   mail and plate, a thud for leather and cloth).
//! * **Mended** (story `repaired`; trigger `whetstone`): by a smith (the story's target), a
//!   few hammer blows on the anvil; one's own blade, the whetstone drawn along its edge four
//!   times (the animation's strokes) and a ring as it is turned to the light; one's own armour,
//!   a kit's awl through leather and a rivet tapped home.
//!
//! Recorded takes where loaded (`assets/audio/tending.json`, and the cloth tears, groans,
//! gasps, anvil and light of other files), synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::AnimationTrigger;

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::beyond::MomentSound;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::singing::Throat;
use crate::speech::{Looks, look_of};
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Recorded takes: `whetstone`, `blade_snap`, `string_snap`, `strap_snap`, `bandage`,
/// `wood_splint`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/tending.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/tending.json: {e}");
                Vec::new()
            })
    })
}

/// A story and a trigger for the same tending this close together are one (s).
const SAME_S: f64 = 6.0;
/// The animation's whetstone strokes (s into its clip, `anim`'s `WHET_STROKES`).
const WHET_STROKES: [f32; 4] = [0.72, 1.32, 1.92, 2.52];
/// The splint's sticks on and its binding tied (s, `anim`'s `SPLINT_SET_AT`, `SPLINT_TIED_AT`).
const SPLINT_SET_S: f32 = 0.8;
const SPLINT_TIED_S: f32 = 2.75;
/// The healer's last press (s, `anim`'s `HEALED_AT`).
const HEALED_S: f32 = 1.9;

/// What a piece of gear is, from its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gear {
    Blade,
    Blunt,
    Bow,
    Metal,
    Leather,
}

impl Gear {
    pub fn of(item: &str) -> Gear {
        let i = item.to_ascii_lowercase();
        let has = |w: &[&str]| w.iter().any(|k| i.contains(k));
        if has(&["bow"]) && !has(&["elbow"]) {
            Gear::Bow
        } else if has(&[
            "sword", "dagger", "knife", "axe", "blade", "spear", "sabre", "saber", "falchion",
            "scythe", "sickle", "glaive", "halberd", "cleaver", "seax", "dirk",
        ]) {
            Gear::Blade
        } else if has(&[
            "mace", "hammer", "club", "staff", "maul", "flail", "cudgel", "pick",
        ]) {
            Gear::Blunt
        } else if has(&[
            "mail",
            "plate",
            "helm",
            "cuirass",
            "gauntlet",
            "greave",
            "iron",
            "steel",
            "brigandine",
            "shield",
            "bracer",
            "coif",
            "sallet",
            "bascinet",
        ]) {
            Gear::Metal
        } else {
            Gear::Leather
        }
    }

    fn weapon(self) -> bool {
        matches!(self, Gear::Blade | Gear::Blunt | Gear::Bow)
    }
}

/// One moment of tending, heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tend {
    Dressed,
    Splint,
    /// The healer's hands (on the healer).
    LayHands,
    /// Healed (on the patient).
    Healed,
    Regrown,
    Worn(Gear),
    Broke(Gear),
    /// Mended by a smith.
    Smith,
    /// One's own blade on the whetstone.
    Whetstone,
    /// One's own armour with a kit.
    Kit,
}

impl Tend {
    pub const ALL: [Tend; 14] = [
        Tend::Dressed,
        Tend::Splint,
        Tend::LayHands,
        Tend::Healed,
        Tend::Regrown,
        Tend::Worn(Gear::Blade),
        Tend::Worn(Gear::Bow),
        Tend::Worn(Gear::Metal),
        Tend::Broke(Gear::Blade),
        Tend::Broke(Gear::Bow),
        Tend::Broke(Gear::Metal),
        Tend::Broke(Gear::Leather),
        Tend::Smith,
        Tend::Whetstone,
    ];

    fn cue(self) -> &'static str {
        match self {
            Tend::Dressed => "tending.dressed",
            Tend::Splint => "tending.splint",
            Tend::LayHands => "tending.lay_hands",
            Tend::Healed => "tending.healed",
            Tend::Regrown => "tending.regrown",
            Tend::Worn(_) => "tending.worn",
            Tend::Broke(_) => "tending.broke",
            Tend::Smith => "tending.smith",
            Tend::Whetstone => "tending.whetstone",
            Tend::Kit => "tending.kit",
        }
    }

    /// The key a story and a trigger for the same tending share.
    fn same(self) -> u8 {
        match self {
            Tend::Splint => 1,
            Tend::Whetstone => 2,
            _ => 0,
        }
    }

    pub fn reach(self) -> f32 {
        match self {
            Tend::Smith => 40.0,
            Tend::Broke(_) => 30.0,
            Tend::LayHands | Tend::Healed | Tend::Regrown => 20.0,
            _ => 15.0,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Tend::Broke(_) | Tend::Smith => 2.0,
            Tend::Worn(_) => 9.0,
            _ => 5.0,
        }
    }
}

/// Linen torn: a quick ripping of threads.
fn tear(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    if rec.take(f, "tear", at, 0.03, 0.6) {
        return;
    }
    let fs = f.fs;
    let b = f.burst(at, 0.35, Biquad::bandpass(fs, 2_400.0, 0.7), 0.05, 0.02);
    b.grains = 0.9;
    b.glide = Some((1_800.0, 3_200.0, 0.7));
    let _ = rng;
}

/// A binding wound round a limb `n` times: soft rustles, each turn rising and falling.
fn wind(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32, n: usize) -> f32 {
    let len = n as f32 * 0.42;
    if rec.take(f, "bandage", at, 0.02, len) {
        return len;
    }
    let fs = f.fs;
    let mut t = at;
    for _ in 0..n {
        let d = rng.range(0.34, 0.46);
        let hz = rng.range(1_500.0, 2_100.0);
        let b = f.burst(t, d, Biquad::bandpass(fs, hz, 0.7), 0.04, 0.4);
        b.grains = 0.4;
        b.glide = Some((hz, hz * 1.3, 0.7));
        t += d;
    }
    t - at
}

/// A knot or a binding pulled tight: a cloth creak.
fn pull(f: &mut Foley, rng: &mut Noise, at: f32, amp: f32) {
    let fs = f.fs;
    let rate = rng.range(40.0, 70.0);
    f.squeal(
        at,
        (0.18 * rate) as u32,
        rate,
        amp,
        modes(
            fs,
            rng.range(900.0, 1_300.0),
            &[(1.0, 0.02, 1.0), (2.3, 0.012, 0.4)],
        ),
    );
    let b = f.burst(at, 0.2, Biquad::bandpass(fs, 2_000.0, 0.8), amp * 0.6, 0.1);
    b.grains = 0.5;
}

/// Short sticks clacked together.
fn sticks(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    if rec.take(f, "wood_splint", at, 0.04, 0.6) {
        return;
    }
    let fs = f.fs;
    for k in 0..3 {
        f.strike(
            at + k as f32 * rng.range(0.1, 0.16),
            0.0008,
            0.1,
            modes(
                fs,
                rng.range(1_100.0, 1_600.0),
                &[(1.0, 0.04, 1.0), (2.6, 0.02, 0.4)],
            ),
        );
    }
}

/// A breath hissed in through the teeth.
fn hiss(f: &mut Foley, at: f32, amp: f32) {
    let fs = f.fs;
    let b = f.burst(at, 0.4, Biquad::bandpass(fs, 4_500.0, 1.2), amp, 0.5);
    b.wobble = 3.0;
}

/// The whetstone drawn along an edge from hilt to point.
fn whet(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    if rec.take(f, "whetstone", at, 0.03, 0.55) {
        return;
    }
    let fs = f.fs;
    let len = rng.range(0.42, 0.5);
    let a = rng.range(3_200.0, 3_800.0);
    let b = f.burst(at, len, Biquad::bandpass(fs, a, 1.6), 0.05, 0.25);
    b.grains = 0.55;
    b.glide = Some((a, a * 1.35, 1.6));
    // The steel singing a little under the stone.
    let s = f.burst(at, len, Biquad::bandpass(fs, 6_800.0, 6.0), 0.012, 0.3);
    s.grains = 0.2;
}

/// A blade's ring as it is turned or struck lightly.
fn ring(f: &mut Foley, rng: &mut Noise, at: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0003,
        force,
        modes(
            fs,
            rng.range(2_100.0, 2_600.0),
            &[(1.0, 0.5, 1.0), (2.9, 0.3, 0.5), (5.1, 0.18, 0.25)],
        ),
    );
}

/// An anvil blow.
fn anvil(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, at: f32) {
    if rec.take(f, "anvil", at, 0.06, 0.9) {
        return;
    }
    let fs = f.fs;
    f.strike(
        at,
        0.0004,
        0.6,
        modes(
            fs,
            rng.range(1_150.0, 1_300.0),
            &[(1.0, 0.6, 1.0), (2.76, 0.4, 0.6), (5.4, 0.25, 0.4)],
        ),
    );
}

/// One moment; `look` the one it is heard on.
pub(crate) fn tend_sound(
    fs: f32,
    what: Tend,
    seed: u64,
    look: Option<(f32, f32)>,
    recordings: &mut Recordings,
    wait: bool,
) -> MomentSound {
    let mut rng = Noise::new(seed | 1);
    let mut m = MomentSound::new(fs, seed);
    let (throat, high) = Throat::of_look(seed, look);
    let base = if high {
        rng.range(200.0, 240.0)
    } else {
        rng.range(100.0, 125.0)
    };
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x5445_4e44),
    };
    let groan = |m: &mut MomentSound, rec: &mut Rec, at: f32| {
        let species = if high { "winded_f" } else { "groan_m" };
        if !rec.take(&mut m.foley, species, at, 0.025, 1.0) {
            m.voice(
                throat,
                base,
                Some(base * 0.85),
                "uh",
                0.3,
                at,
                0.05,
                at + 0.45,
                0.15,
                0.3,
            );
        }
    };
    m.len = match what {
        Tend::Dressed => {
            tear(&mut m.foley, &mut rng, &mut rec, 0.0);
            let n = wind(&mut m.foley, &mut rng, &mut rec, 0.6, 4);
            pull(&mut m.foley, &mut rng, 0.7 + n, 0.04);
            hiss(&mut m.foley, 0.75 + n, 0.035);
            n + 1.5
        }
        Tend::Splint => {
            sticks(&mut m.foley, &mut rng, &mut rec, SPLINT_SET_S - 0.1);
            wind(&mut m.foley, &mut rng, &mut rec, SPLINT_SET_S + 0.35, 4);
            pull(&mut m.foley, &mut rng, SPLINT_TIED_S - 0.25, 0.05);
            pull(&mut m.foley, &mut rng, SPLINT_TIED_S + 0.1, 0.06);
            groan(&mut m, &mut rec, SPLINT_TIED_S + 0.1);
            3.9
        }
        Tend::LayHands => {
            // A soft bright shimmer gathering under the palms and blooming at the press.
            if !rec.take(&mut m.foley, "light_long", 0.2, 0.03, 1.8) {
                let b = m
                    .foley
                    .burst(0.2, 1.7, Biquad::bandpass(fs, 3_000.0, 2.0), 0.02, 0.8);
                b.wobble = 4.0;
            }
            for (k, hz) in [523.0f32, 659.0, 784.0].into_iter().enumerate() {
                m.horn(
                    hz,
                    0.3 + 0.2 * k as f32,
                    0.9,
                    HEALED_S + 0.1,
                    0.9,
                    0.012,
                    0.2,
                );
            }
            if !rec.take(&mut m.foley, "light", HEALED_S, 0.03, 1.0) {
                ring(&mut m.foley, &mut rng, HEALED_S, 0.04);
            }
            3.2
        }
        Tend::Healed => {
            let species = if high { "relief_f" } else { "relief_m" };
            if !rec.take(&mut m.foley, species, 0.2, 0.03, 2.0)
                && !rec.take(&mut m.foley, "relief", 0.2, 0.03, 2.0)
            {
                let b = m
                    .foley
                    .burst(0.2, 1.4, Biquad::bandpass(fs, 800.0, 0.8), 0.05, 0.15);
                b.glide = Some((900.0, 600.0, 0.8));
            }
            2.4
        }
        Tend::Regrown => {
            let b = m
                .foley
                .burst(0.0, 1.6, Biquad::bandpass(fs, 500.0, 0.8), 0.04, 0.5);
            b.grains = 0.9;
            b.wobble = 5.0;
            if !rec.take(&mut m.foley, "flesh", 0.3, 0.012, 1.0) {
                let b = m
                    .foley
                    .burst(0.3, 0.8, Biquad::bandpass(fs, 1_100.0, 0.8), 0.03, 0.3);
                b.grains = 0.8;
            }
            if !rec.take(&mut m.foley, "bone_crack", 1.4, 0.015, 0.5) {
                m.foley.strike(
                    1.4,
                    0.0005,
                    0.3,
                    modes(fs, 900.0, &[(1.0, 0.02, 1.0), (2.3, 0.012, 0.5)]),
                );
            }
            if !rec.take(&mut m.foley, "gasp", 1.55, 0.05, 0.8) {
                hiss(&mut m.foley, 1.55, 0.04);
            }
            2.6
        }
        Tend::Worn(g) => {
            match g {
                Gear::Blade | Gear::Metal => {
                    // A dull, short ping: the edge or the plate no longer rings true.
                    let f = &mut m.foley;
                    f.strike(
                        0.0,
                        0.0006,
                        0.2,
                        modes(
                            fs,
                            rng.range(1_500.0, 1_900.0),
                            &[(1.0, 0.06, 1.0), (2.3, 0.04, 0.5), (3.1, 0.03, 0.4)],
                        ),
                    );
                    let b = f.burst(0.0, 0.08, Biquad::bandpass(fs, 600.0, 1.0), 0.04, 0.01);
                    b.grains = 0.6;
                }
                Gear::Bow | Gear::Blunt => {
                    let rate = rng.range(25.0, 40.0);
                    m.foley.squeal(
                        0.0,
                        (0.35 * rate) as u32,
                        rate,
                        0.12,
                        modes(
                            fs,
                            rng.range(350.0, 500.0),
                            &[(1.0, 0.03, 1.0), (2.2, 0.02, 0.4)],
                        ),
                    );
                }
                Gear::Leather => pull(&mut m.foley, &mut rng, 0.0, 0.1),
            }
            0.8
        }
        Tend::Broke(g) => {
            match g {
                Gear::Blade | Gear::Blunt => {
                    // The snap, and the broken piece ringing as it falls on the ground.
                    if !rec.take(&mut m.foley, "blade_snap", 0.0, 0.06, 1.0) {
                        let f = &mut m.foley;
                        f.strike(
                            0.0,
                            0.0002,
                            0.5,
                            modes(
                                fs,
                                rng.range(2_800.0, 3_400.0),
                                &[(1.0, 0.25, 1.0), (1.47, 0.2, 0.7), (3.3, 0.12, 0.4)],
                            ),
                        );
                        let b = f.burst(0.0, 0.05, Biquad::highpass(fs, 2_000.0, 0.7), 0.15, 0.002);
                        b.grains = 0.8;
                    }
                    let at = rng.range(0.45, 0.6);
                    ring(&mut m.foley, &mut rng, at, 0.15);
                    let at2 = at + rng.range(0.12, 0.18);
                    ring(&mut m.foley, &mut rng, at2, 0.06);
                }
                Gear::Bow => {
                    if !rec.take(&mut m.foley, "string_snap", 0.0, 0.05, 0.8) {
                        let b =
                            m.foley
                                .burst(0.0, 0.12, Biquad::bandpass(fs, 900.0, 1.0), 0.15, 0.001);
                        b.glide = Some((1_400.0, 300.0, 1.0));
                        m.foley
                            .strike(0.0, 0.002, 0.2, modes(fs, 220.0, &[(1.0, 0.1, 1.0)]));
                    }
                }
                Gear::Metal | Gear::Leather => {
                    // The strap gives, and the piece falls.
                    if !rec.take(&mut m.foley, "strap_snap", 0.0, 0.04, 0.6) {
                        let b = m.foley.burst(
                            0.0,
                            0.15,
                            Biquad::bandpass(fs, 1_400.0, 0.8),
                            0.08,
                            0.005,
                        );
                        b.grains = 0.8;
                    }
                    let at = rng.range(0.4, 0.5);
                    if g == Gear::Metal {
                        crate::shops::tap(&mut m.foley, &mut rng, at, 0.4);
                        ring(&mut m.foley, &mut rng, at, 0.05);
                        m.foley.strike(
                            at + 0.12,
                            0.0005,
                            0.12,
                            modes(
                                fs,
                                rng.range(700.0, 900.0),
                                &[(1.0, 0.15, 1.0), (2.4, 0.1, 0.5)],
                            ),
                        );
                    } else {
                        m.foley
                            .strike(at, 0.006, 0.25, modes(fs, 120.0, &[(1.0, 0.05, 1.0)]));
                    }
                }
            }
            1.4
        }
        Tend::Smith => {
            for k in 0..4 {
                let at = 0.1 + k as f32 * rng.range(0.55, 0.65);
                anvil(&mut m.foley, &mut rng, &mut rec, at);
            }
            2.9
        }
        Tend::Whetstone => {
            for t in WHET_STROKES {
                whet(&mut m.foley, &mut rng, &mut rec, t - 0.05);
            }
            ring(&mut m.foley, &mut rng, 3.1, 0.03);
            3.9
        }
        Tend::Kit => {
            // The awl through the leather, the thread drawn, a rivet tapped home.
            let f = &mut m.foley;
            for k in 0..3 {
                let t = 0.1 + k as f32 * 0.55;
                let b = f.burst(t, 0.06, Biquad::bandpass(fs, 1_800.0, 1.0), 0.06, 0.01);
                b.grains = 0.7;
                let b = f.burst(t + 0.15, 0.3, Biquad::bandpass(fs, 2_600.0, 1.5), 0.03, 0.2);
                b.glide = Some((2_200.0, 3_000.0, 1.5));
            }
            for k in 0..3 {
                crate::shops::tap(f, &mut rng, 1.9 + k as f32 * 0.22, 0.35);
            }
            2.8
        }
    };
    m.foley.last(m.len);
    m
}

/// Tending lately heard: when each body last had a splint or a honing (s), by kind.
#[derive(Resource, Default)]
pub struct Tendings {
    recent: HashMap<(Entity, u8), f64>,
    played: u64,
}

/// Hurts tended and gear worn, heard (`Update`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tend_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    places: Query<&GlobalTransform>,
    looks: Looks,
    mut recordings: ResMut<Recordings>,
    mut state: ResMut<Tendings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    st.recent.retain(|_, t| now - *t < SAME_S);
    let mut moments: Vec<(Entity, Tend)> = Vec::new();
    for t in triggers.read() {
        let what = match t.name.as_str() {
            "splint" => Tend::Splint,
            "whetstone" => Tend::Whetstone,
            "lay_hands" => Tend::LayHands,
            _ => continue,
        };
        moments.push((t.entity, what));
    }
    for ev in stories.read() {
        let Some(who) = ev.actor else {
            continue;
        };
        let what = match ev.kind.as_str() {
            "wound_dressed" => Tend::Dressed,
            "splinted" => Tend::Splint,
            "healed" => Tend::Healed,
            "limb_regrown" => Tend::Regrown,
            "gear_worn" => Tend::Worn(Gear::of(&ev.item)),
            "gear_broke" => Tend::Broke(Gear::of(&ev.item)),
            "repaired" => match (ev.target, Gear::of(&ev.item)) {
                (Some(smith), _) => {
                    moments.push((smith, Tend::Smith));
                    continue;
                }
                (None, g) if g.weapon() => Tend::Whetstone,
                _ => Tend::Kit,
            },
            _ => continue,
        };
        moments.push((who, what));
    }
    if !audio.is_running() || !settings.tending {
        return;
    }
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    let ears = audio.listener_position();
    for (who, what) in moments {
        // A story and a trigger for one splint or one honing are heard once.
        if what.same() != 0 {
            let key = (who, what.same());
            if st.recent.contains_key(&key) {
                continue;
            }
            st.recent.insert(key, now);
        }
        let Ok(t) = places.get(who) else {
            continue;
        };
        let height = match what {
            Tend::Splint => 0.4,
            Tend::Broke(_) => 0.6,
            Tend::Smith => 0.9,
            Tend::Healed | Tend::Regrown => 1.5,
            _ => 1.1,
        };
        let p = t.translation() + DVec3::Y * height;
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        st.played += 1;
        let seed = 0x5445_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let look = look_of(&looks, who);
        let sound = tend_sound(fs, what, seed, look, &mut recordings, wait);
        let id = audio.play_boxed(
            Box::new(sound),
            PlayOptions::at(p)
                .range(1.2, what.reach())
                .follow(who)
                .gain_db(what.gain_db())
                .reverb(0.2),
        );
        if !id.is_none() {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue().into(),
                loudness: 0.1,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn every_moment_of_tending_sounds_and_ends() {
        let mut rec = Recordings::default();
        for what in Tend::ALL
            .into_iter()
            .chain([Tend::Kit, Tend::Broke(Gear::Blunt)])
        {
            for (seed, look) in [(3, None), (8, Some((0.0, 0.4))), (21, Some((1.0, 0.7)))] {
                let mut m = tend_sound(FS, what, seed, look, &mut rec, false);
                let mut buf = vec![0.0f32; (6.0 * FS) as usize];
                let n = m.fill(&mut buf);
                assert!(n < buf.len(), "{what:?} never ends");
                let peak = buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()));
                assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
            }
        }
    }

    #[test]
    fn gear_is_told_by_its_name() {
        assert_eq!(Gear::of("arming_sword"), Gear::Blade);
        assert_eq!(Gear::of("hunting_bow"), Gear::Bow);
        assert_eq!(Gear::of("mail_hauberk"), Gear::Metal);
        assert_eq!(Gear::of("leather_jerkin"), Gear::Leather);
        assert_eq!(Gear::of("flanged_mace"), Gear::Blunt);
        assert_ne!(Gear::of("elbow_cop"), Gear::Bow);
    }
}
