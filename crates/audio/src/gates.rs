//! The RPG's cave works: iron gates on their levers and keys, hidden ways behind loose stones,
//! ore seams struck with a pick, and a bounty's chits paid out at the notice board.
//!
//! * **A lever** (story events `gate_opened`, `gate_shut`; the gate is the target): the lever
//!   thrown with an iron clunk where the one who pulled it stands, then at the gate (following
//!   it up or down) the pawl clicking over its ratchet, the chain running and the bars grinding
//!   in their grooves for [`GATE_TRAVEL_S`]; opened, they lock up with a clank; shut, they come
//!   down on the stone with a slam that rings round the cave.
//! * **A key** (`gate_unlocked`): the key turned in the gate's lock, the bolt drawn, and the
//!   bars going up as for a lever.
//! * **A draught** (`hidden_found`; the stones are the target): air whistling softly through
//!   the gaps in the loose stones, a little grit trickling.
//! * **The way opened** (`hidden_way`): the stones pulled down, tumbling and knocking on the
//!   floor, rubble settling and dust.
//! * **Ore struck** (`ore_struck`; the seam is the target): the pick's iron rings on the rock,
//!   the stone cracks, and the chips patter down round your feet.
//! * **A bounty paid** (`bounty_paid`, `amount` chits): copper counted into your palm.
//! * **A barred gate** (a timber bar named "… gate bar", like Halfbell's; whoever moves it):
//!   raised [`BAR_JUMP_M`] or more, it is dropped across the leaves into its iron staples, a
//!   heavy wooden thump with the staples clanking at both ends and the leaves shuddering;
//!   lowered, it knocks up out of its staples, and is laid down where it now lies with a
//!   thud and a bounce.
//!
//! A gate's story events with a person or nobody as the target (Halfbell's watch letting the
//! hero through, shutting on a hue) are not the cave works: their leaves are doors
//! ([`crate::doors`]) and their bar is heard as above.
//!
//! From recordings where there are takes (a real gate on its cog and chain, anchor and hoist
//! chains, a ratchet winch, big switches, heavy iron doors slammed, wind through door gaps;
//! the shared `unlock`, `stone_set`, `rock_crumble`, `grit` and `coins`), synthesized
//! otherwise.

use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::animation::AnimationParams;
use engine_world::{Appearance, StoryEvent};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::market::Stall;
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// A gate's bars take this long to slide all the way (the RPG's `GATE_SPEED` 0.4 a second).
pub const GATE_TRAVEL_S: f32 = 2.5;
/// Heard within, m: a gate and a rockfall carry; a draught is close.
pub const GATE_M: f32 = 45.0;
pub const LEVER_M: f32 = 25.0;
pub const DRAUGHT_M: f32 = 10.0;
pub const PICK_M: f32 = 35.0;
pub const PAID_M: f32 = 12.0;
pub const BAR_M: f32 = 35.0;
/// A gate bar moved up at least this far is put across, down this far taken off, m.
pub const BAR_JUMP_M: f64 = 0.5;
/// How long after it comes off a bar is laid down, s.
pub const BAR_LAID_AFTER_S: f32 = 1.1;

/// Recorded takes: `gate_grind`, `gate_chain`, `gate_lever`, `gate_slam`, `draught`.
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/gates.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/gates.json: {e}");
                Vec::new()
            })
    })
}

/// One thing heard from the cave works.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Moment {
    /// A gate's lever thrown (to open it, or to shut it).
    Lever(bool),
    /// A key turned in a gate's lock.
    Unlocked,
    /// A gate's bars sliding up (true) or down.
    Slide(bool),
    /// A draught felt through loose stones.
    Draught,
    /// Loose stones pulled down.
    Tumble,
    /// An ore seam struck with a pick.
    Ore,
    /// Chits paid out.
    Paid(f32),
    /// A gate's bar dropped across into its staples.
    Barred,
    /// A gate's bar lifted out of its staples.
    Unbarred,
    /// A gate's bar laid down on the ground.
    BarLaid,
}

impl Moment {
    /// What a story event sets off: the first moment, and the gate's slide after it.
    pub fn of(kind: &str, amount: f64) -> Option<(Self, Option<Self>)> {
        Some(match kind {
            "gate_opened" => (Moment::Lever(true), Some(Moment::Slide(true))),
            "gate_shut" => (Moment::Lever(false), Some(Moment::Slide(false))),
            "gate_unlocked" => (Moment::Unlocked, Some(Moment::Slide(true))),
            "hidden_found" => (Moment::Draught, None),
            "hidden_way" => (Moment::Tumble, None),
            "ore_struck" => (Moment::Ore, None),
            "bounty_paid" => (Moment::Paid(amount.max(1.0) as f32), None),
            _ => return None,
        })
    }

    fn cue(self) -> &'static str {
        match self {
            Moment::Lever(_) => "gate.lever",
            Moment::Unlocked => "gate.unlocked",
            Moment::Slide(true) => "gate.opening",
            Moment::Slide(false) => "gate.shutting",
            Moment::Draught => "hidden.draught",
            Moment::Tumble => "hidden.tumble",
            Moment::Ore => "ore.struck",
            Moment::Paid(_) => "bounty.paid",
            Moment::Barred => "gate.barred",
            Moment::Unbarred => "gate.unbarred",
            Moment::BarLaid => "gate.bar_laid",
        }
    }

    fn reach(self) -> f32 {
        match self {
            Moment::Slide(_) | Moment::Tumble => GATE_M,
            Moment::Lever(_) | Moment::Unlocked => LEVER_M,
            Moment::Draught => DRAUGHT_M,
            Moment::Ore => PICK_M,
            Moment::Paid(_) => PAID_M,
            Moment::Barred | Moment::Unbarred | Moment::BarLaid => BAR_M,
        }
    }

    fn gain_db(self) -> f32 {
        match self {
            Moment::Slide(_) => -2.0,
            Moment::Tumble => -3.0,
            Moment::Ore => -5.0,
            Moment::Lever(_) | Moment::Unlocked => -3.0,
            Moment::Draught => -4.0,
            Moment::Paid(_) => 0.0,
            Moment::Barred | Moment::Unbarred | Moment::BarLaid => -3.0,
        }
    }

    /// How long after the first moment the slide begins, s.
    fn after(self) -> f32 {
        match self {
            Moment::Unlocked => 0.9,
            _ => 0.3,
        }
    }
}

/// Iron struck: a pawl, a catch, the bars' end. `hz` its pitch, `ring` how long it rings.
fn iron(f: &mut Foley, at: f32, hz: f32, force: f32, ring: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0012,
        force,
        modes(
            fs,
            hz,
            &[
                (1.0, 0.08 * ring, 1.0),
                (2.41, 0.06 * ring, 0.6),
                (3.9, 0.04 * ring, 0.4),
                (6.3, 0.025 * ring, 0.25),
            ],
        ),
    );
}

/// Heavy timber knocking: the bar on its staples or the ground, `force` 0..1.
fn timber(f: &mut Foley, at: f32, force: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.burst(
        at,
        0.09,
        Biquad::lowpass(fs, 520.0, 0.7),
        0.35 * force,
        0.003,
    );
    f.strike(
        at,
        0.004,
        0.7 * force,
        modes(
            fs,
            rng.range(150.0, 210.0),
            &[(1.0, 0.05, 1.0), (2.6, 0.03, 0.5), (4.3, 0.018, 0.3)],
        ),
    );
}

/// Stone knocking on stone, `size` 0..1.
fn knock(f: &mut Foley, at: f32, size: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.burst(
        at,
        0.05 + 0.08 * size,
        Biquad::lowpass(fs, 380.0 + 600.0 * (1.0 - size), 0.7),
        0.2 + 0.4 * size,
        0.02,
    );
    f.strike(
        at,
        0.003,
        0.3 + 0.5 * size,
        modes(
            fs,
            rng.range(140.0, 260.0) * (1.6 - size),
            &[(1.0, 0.05, 1.0), (2.2, 0.04, 0.5), (3.7, 0.025, 0.3)],
        ),
    );
}

/// A pebble or chip landing: a tiny bright tick.
fn chip(f: &mut Foley, at: f32, rng: &mut Noise) {
    let fs = f.fs;
    f.strike(
        at,
        0.0004,
        rng.range(0.04, 0.12),
        modes(
            fs,
            rng.range(2_400.0, 4_200.0),
            &[(1.0, 0.02, 1.0), (2.3, 0.015, 0.4)],
        ),
    );
}

/// Someone, not a thing: animated or with a look.
type PersonFilter = Or<(With<AnimationParams>, With<Appearance>)>;

/// Gate bars, found by name ("… gate bar"), heard when they are put across or taken off.
#[allow(clippy::too_many_arguments)]
pub(crate) fn gate_bars(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    named: Query<(Entity, &Name), Added<Name>>,
    places: Query<&Transform>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut bars: Local<Vec<(Entity, DVec3)>>,
    mut played: Local<u64>,
) {
    for (e, n) in &named {
        if n.as_str().ends_with("gate bar")
            && let Ok(t) = places.get(e)
        {
            bars.push((e, t.translation));
        }
    }
    if bars.is_empty() {
        return;
    }
    let on = audio.is_running() && settings.gates;
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    bars.retain_mut(|(e, was)| {
        let Ok(t) = places.get(*e) else {
            return false;
        };
        let now = t.translation;
        let rise = now.y - was.y;
        let old = std::mem::replace(was, now);
        if !on || rise.abs() < BAR_JUMP_M {
            return true;
        }
        let moments: &[(Moment, DVec3, f32)] = if rise > 0.0 {
            &[(Moment::Barred, now, 0.0)]
        } else {
            &[
                (Moment::Unbarred, old, 0.0),
                (Moment::BarLaid, now, BAR_LAID_AFTER_S),
            ]
        };
        for &(m, p, delay) in moments {
            if p.distance(ears) >= m.reach() as f64 {
                continue;
            }
            *played += 1;
            let seed = 0x4241_0000 ^ played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let f = sound(fs, m, seed, &mut recordings, wait);
            let id = audio.play_boxed(
                Box::new(f),
                PlayOptions::at(p)
                    .range(1.5, m.reach())
                    .reverb(0.45)
                    .gain_db(m.gain_db())
                    .delay(delay),
            );
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(p),
                    name: m.cue().into(),
                    loudness: 0.3,
                });
            }
        }
        true
    });
}

/// What a cave-works moment sounds like.
pub(crate) fn sound(
    fs: f32,
    moment: Moment,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> Foley {
    if let Moment::Paid(n) = moment {
        return crate::market::sound(Stall::Paid(n.min(6.0)), fs, seed, recordings, wait);
    }
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x4741_5445));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4341_5645),
    };
    let len = match moment {
        Moment::Lever(open) => {
            // The handle's creak as it comes over, then the throw home.
            let c = f.burst(0.0, 0.22, Biquad::bandpass(fs, 900.0, 3.0), 0.03, 0.6);
            c.wobble = 7.0;
            if !rec.take(&mut f, "gate_lever", 0.18, 0.06, 0.9) {
                iron(&mut f, 0.2, 260.0, 0.9, 1.4);
                f.burst(0.2, 0.08, Biquad::lowpass(fs, 400.0, 0.7), 0.3, 0.01);
            }
            // The catch dropping into its notch.
            iron(&mut f, if open { 0.42 } else { 0.38 }, 1_150.0, 0.25, 0.8);
            1.2
        }
        Moment::Unlocked => {
            // The big key in, turned against the wards, the bolt drawn back.
            iron(&mut f, 0.0, 1_900.0, 0.12, 0.6);
            if !rec.take(&mut f, "unlock", 0.15, 0.03, 0.8) {
                let s = f.burst(0.15, 0.25, Biquad::bandpass(fs, 2_200.0, 1.5), 0.04, 0.3);
                s.grains = 0.2;
                iron(&mut f, 0.45, 900.0, 0.4, 1.0);
            }
            let b = f.burst(0.6, 0.18, Biquad::bandpass(fs, 700.0, 1.2), 0.08, 0.2);
            b.grains = 0.1;
            iron(&mut f, 0.78, 520.0, 0.5, 1.2);
            1.2
        }
        Moment::Slide(up) => {
            let t = GATE_TRAVEL_S;
            // The chain running over its wheel and the bars grinding in their grooves.
            let chain = rec.take(&mut f, "gate_chain", 0.0, 0.05, t + 0.1);
            let grind = rec.take(&mut f, "gate_grind", 0.05, 0.06, t);
            if !grind {
                let g = f.burst(0.0, t, Biquad::bandpass(fs, 520.0, 1.6), 0.07, 0.15);
                g.grains = 0.6;
                g.wobble = 3.0;
            }
            // The pawl over the ratchet (only winding up; down, the chain pays out free).
            let pawl = if up { 7.5 } else { 0.0 };
            let mut k = 0.0;
            while pawl > 0.0 && k < t {
                iron(&mut f, k, rng.range(1_500.0, 1_800.0), 0.1, 0.5);
                k += 1.0 / pawl;
            }
            if !chain {
                let mut k = 0.0;
                while k < t {
                    iron(&mut f, k, rng.range(2_200.0, 3_200.0), 0.05, 0.4);
                    k += rng.range(0.03, 0.07);
                }
            }
            if up {
                // Locked up at the top.
                iron(&mut f, t, 640.0, 0.6, 1.5);
                iron(&mut f, t + 0.06, 1_300.0, 0.25, 1.0);
                t + 1.2
            } else {
                // Down on the stone: the slam, and the bars ringing.
                if !rec.take(&mut f, "gate_slam", t - 0.02, 0.09, 2.5) {
                    f.burst(t, 0.12, Biquad::lowpass(fs, 300.0, 0.7), 0.6, 0.005);
                }
                iron(&mut f, t, 210.0, 0.9, 3.0);
                iron(&mut f, t + 0.01, 470.0, 0.5, 2.5);
                t + 2.6
            }
        }
        Moment::Barred => {
            // Swung up against the leaves, slid along them, dropped home into both staples.
            if !rec.take(&mut f, "log_clunk", 0.0, 0.025, 0.6) {
                timber(&mut f, 0.0, 0.35, &mut rng);
            }
            let s = f.burst(0.12, 0.3, Biquad::bandpass(fs, 700.0, 1.2), 0.03, 0.1);
            s.grains = 0.4;
            if !rec.take(&mut f, "beam_drop", 0.48, 0.07, 1.2) {
                timber(&mut f, 0.5, 1.0, &mut rng);
            }
            iron(&mut f, 0.5, 380.0, 0.5, 1.2);
            iron(&mut f, 0.53, 520.0, 0.4, 1.0);
            // The leaves shudder against it.
            f.burst(0.52, 0.18, Biquad::lowpass(fs, 160.0, 0.7), 0.25, 0.01);
            1.9
        }
        Moment::Unbarred => {
            // Knocked up out of the staples, wood on iron, and dragged clear of the leaves.
            iron(&mut f, 0.0, 520.0, 0.3, 0.8);
            iron(&mut f, 0.05, 380.0, 0.25, 0.8);
            if !rec.take(&mut f, "log_clunk", 0.02, 0.02, 0.6) {
                timber(&mut f, 0.02, 0.3, &mut rng);
            }
            let s = f.burst(0.15, 0.35, Biquad::bandpass(fs, 650.0, 1.2), 0.03, 0.1);
            s.grains = 0.4;
            1.0
        }
        Moment::BarLaid => {
            // Let down on the ground along the wall: a thud and a bounce.
            if !rec.take(&mut f, "beam_drop", 0.0, 0.05, 1.2) {
                timber(&mut f, 0.0, 0.8, &mut rng);
            }
            timber(&mut f, 0.13, 0.3, &mut rng);
            1.4
        }
        Moment::Draught => {
            if !rec.take(&mut f, "draught", 0.0, 0.025, 3.5) {
                let w = f.burst(0.0, 3.2, Biquad::bandpass(fs, 1_100.0, 6.0), 0.03, 0.4);
                w.glide = Some((900.0, 1_400.0, 7.0));
                w.wobble = 0.6;
            }
            // A little grit trickling from the gaps.
            let mut t = 0.4;
            for _ in 0..rng.range(3.0, 6.0) as usize {
                chip(&mut f, t, &mut rng);
                t += rng.range(0.15, 0.5);
            }
            3.6
        }
        Moment::Tumble => {
            // The first stones dragged out, then the wall coming down in a run.
            let _ = rec.take(&mut f, "stone_grind", 0.0, 0.04, 0.7);
            let mut t = 0.45;
            for k in 0..rng.range(6.0, 9.0) as usize {
                let size = rng.range(0.4, 1.0);
                let took = k % 3 == 0 && rec.take(&mut f, "stone_set", t, 0.07 * size, 0.6);
                if !took {
                    knock(&mut f, t, size, &mut rng);
                }
                // A roll or a bounce after.
                if rng.chance(0.5) {
                    knock(&mut f, t + rng.range(0.08, 0.2), size * 0.4, &mut rng);
                }
                t += rng.range(0.06, 0.22);
            }
            let _ = rec.take(&mut f, "rock_crumble", 0.6, 0.05, 1.6);
            if !rec.take(&mut f, "grit", t + 0.1, 0.02, 1.4) {
                let g = f.burst(t, 1.2, Biquad::highpass(fs, 2_000.0, 0.7), 0.02, 0.3);
                g.grains = 0.3;
            }
            t + 1.6
        }
        Moment::Ore => {
            // Iron on rock: a hard ring and the crack of the stone.
            iron(&mut f, 0.0, rng.range(2_100.0, 2_500.0), 0.8, 1.2);
            iron(&mut f, 0.0, rng.range(780.0, 900.0), 0.4, 0.8);
            f.burst(0.0, 0.05, Biquad::bandpass(fs, 1_800.0, 0.8), 0.35, 0.002);
            knock(&mut f, 0.004, 0.5, &mut rng);
            // Seven chips fly and land round the feet.
            for _ in 0..7 {
                chip(&mut f, rng.range(0.25, 0.65), &mut rng);
            }
            if !rec.take(&mut f, "grit", 0.15, 0.015, 0.7) {
                let g = f.burst(0.1, 0.5, Biquad::highpass(fs, 2_500.0, 0.7), 0.015, 0.2);
                g.grains = 0.25;
            }
            1.1
        }
        Moment::Paid(_) => unreachable!(),
    };
    f.last(len);
    f
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn gate_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    mut stories: MessageReader<StoryEvent>,
    places: Query<&GlobalTransform>,
    people: Query<(), PersonFilter>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
    mut played: Local<u64>,
) {
    if !audio.is_running() || !settings.gates {
        stories.clear();
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    for s in stories.read() {
        let Some((first, then)) = Moment::of(&s.kind, s.amount) else {
            continue;
        };
        // A gate opened for a person or shut with no gate named is a town's gate (Halfbell's
        // watch): doors and a bar, heard as such, not the cave works' bars.
        if matches!(first, Moment::Lever(_)) && s.target.is_none_or(|t| people.contains(t)) {
            continue;
        }
        let at = |e: Option<Entity>| e.and_then(|e| places.get(e).ok()).map(|t| t.translation());
        // A lever is pulled and the chits counted where the player stands; the rest happen
        // at the target (the gate, the stones, the seam).
        let by_actor = matches!(first, Moment::Lever(_) | Moment::Paid(_));
        let here = if by_actor {
            at(s.actor).or_else(|| at(s.target))
        } else {
            at(s.target).or_else(|| at(s.actor))
        };
        let moments = [
            (first, here, if by_actor { s.actor } else { s.target }, 0.0),
            (
                then.unwrap_or(first),
                at(s.target),
                s.target,
                if then.is_some() { first.after() } else { -1.0 },
            ),
        ];
        for (m, p, follow, delay) in moments {
            let Some(p) = p.filter(|p| p.distance(ears) < m.reach() as f64) else {
                continue;
            };
            if delay < 0.0 {
                continue;
            }
            *played += 1;
            let seed = 0x4741_0000 ^ played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let lift = match m {
                Moment::Lever(_) | Moment::Unlocked | Moment::Paid(_) => 1.0,
                Moment::Slide(_) => 1.2,
                _ => 0.3,
            };
            let p = p + DVec3::Y * lift;
            let f = sound(fs, m, seed, &mut recordings, wait);
            let mut o = PlayOptions::at(p)
                .range(1.5, m.reach())
                .reverb(0.45)
                .gain_db(m.gain_db())
                .delay(delay);
            if matches!(m, Moment::Slide(_))
                && let Some(e) = follow
            {
                o = o.follow(e);
            }
            let id = audio.play_boxed(Box::new(f), o);
            if !id.is_none() {
                cues.write(AudioCue {
                    voice: id,
                    position: Some(p),
                    name: m.cue().into(),
                    loudness: match m {
                        Moment::Slide(_) | Moment::Tumble => 0.5,
                        Moment::Ore => 0.35,
                        _ => 0.1,
                    },
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Sound;

    const FS: f32 = 48_000.0;

    #[test]
    fn cave_work_moments_are_read_from_story_events() {
        assert_eq!(
            Moment::of("gate_opened", 1.0),
            Some((Moment::Lever(true), Some(Moment::Slide(true))))
        );
        assert_eq!(
            Moment::of("gate_shut", 1.0),
            Some((Moment::Lever(false), Some(Moment::Slide(false))))
        );
        assert_eq!(
            Moment::of("gate_unlocked", 1.0).map(|m| m.1),
            Some(Some(Moment::Slide(true)))
        );
        assert_eq!(Moment::of("hidden_way", 1.0), Some((Moment::Tumble, None)));
        assert_eq!(Moment::of("ore_struck", 1.0), Some((Moment::Ore, None)));
        assert_eq!(
            Moment::of("bounty_paid", 40.0),
            Some((Moment::Paid(40.0), None))
        );
        assert_eq!(Moment::of("bounty_done", 1.0), None);
    }

    #[test]
    fn every_moment_is_heard_none_clips_and_a_draught_is_the_faintest() {
        let mut rec = Recordings::default();
        let mut level = |m: Moment| {
            let mut f = sound(FS, m, 5, &mut rec, false);
            let mut buf = vec![0.0f32; (8.0 * FS) as usize];
            let n = f.fill(&mut buf);
            assert!(n > 0, "{m:?}");
            buf[..n].iter().fold(0.0f32, |a, v| a.max(v.abs()))
        };
        let draught = level(Moment::Draught);
        for m in [
            Moment::Lever(true),
            Moment::Unlocked,
            Moment::Slide(true),
            Moment::Slide(false),
            Moment::Tumble,
            Moment::Ore,
            Moment::Paid(30.0),
            Moment::Barred,
            Moment::Unbarred,
            Moment::BarLaid,
        ] {
            let l = level(m);
            assert!(l > draught && l < 0.99, "{m:?} {l} (draught {draught})");
        }
        assert!(draught > 0.002, "{draught}");
    }
}
