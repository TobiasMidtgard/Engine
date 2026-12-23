//! Crafts out of doors (the NPC AI's crafts): the town's craftspeople at work before their
//! workshop doors, heard at it.
//!
//! * **At work** (the worker's param by craft while it is at its pitch): the cooper's hammer
//!   on the hoop driver, tock after tock with the cask booming under it, then a pause as it
//!   moves the driver round; the tanner's fleshing knife pushed wet down the hide over the
//!   beam; the net maker's needle drawn through and each knot tugged tight; the potter's kick
//!   wheel thumping round under the foot with the wet clay squelching between the hands; the
//!   spinner's spindle flicked into a whirring spin that dies away as the yarn winds on; the
//!   boatwright's plane hissing down a strake; the joiner's saw going in strokes, push and
//!   pull; the ropemaker's wheel creaking round at the door while the yarn hisses, paying out
//!   as it walks backward down the street (`twist_rope`).
//! * **A piece done** (trigger `set_aside` or `set_aside_left`): set by the wall as it is: a cask rolled and
//!   stood with a hollow boom, a hide slapped over the frame, a net bundled down, a pot set
//!   soft on the drying plank, a spindle of yarn dropped in the basket, a planed board laid on
//!   the pile, a coil of rope thumped down.
//! * **Out and in** (triggers `set_out` and `pack_in`, with story events `craft_out` and
//!   `craft_in`): the work carried out and set up, trestles and stool knocked down on the
//!   cobbles, and carried back in at the day's end. The first day a worker is heard its goes
//!   out come before anything names its craft, so only its goes in are heard.
//!
//! The craft is from the story events (`craft_out`, `craft_made`, `craft_in` name it). The
//! cooper's `hammer` is its own here, not an anvil's (`work.rs` leaves it); a craftsperson's
//! `take_in` is its work's, not the washing's.
//!
//! Recorded takes where in (`potter_wheel` in `assets/audio/trades.json`; `hand_saw`,
//! `wood_plank` and `mallet` of the homes, `scrape` of the crafting, `flesh`, `cloth`),
//! synthesized otherwise.

use std::collections::HashMap;
use std::sync::OnceLock;

use engine_core::math::DVec3;
use engine_core::prelude::*;
use engine_world::StoryEvent;
use engine_world::animation::{AnimationParams, AnimationTrigger};

use crate::animal_takes::TakeFile;
use crate::belongings::Rec;
use crate::dsp::{Biquad, Noise};
use crate::foley::{Foley, modes};
use crate::recordings::Recordings;
use crate::{Audio, AudioCue, AudioSettings, PlayOptions};

/// Workers heard at once, the nearest.
const MOST_AT_ONCE: usize = 5;
/// A rope walk's wheel is where `twist_rope` came on, until it stops for this long (s).
const WHEEL_KEPT_S: f64 = 30.0;

/// Recorded takes: `potter_wheel` (a potter at the wheel, the clay under the hands).
pub fn takes() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Json {
            files: Vec<TakeFile>,
        }
        serde_json::from_str::<Json>(include_str!("../../../assets/audio/trades.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/trades.json: {e}");
                Vec::new()
            })
    })
}

/// A craft worked out of doors (the NPC AI's `Craft`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Trade {
    Cooper,
    Tanner,
    NetMaker,
    Ropemaker,
    Potter,
    Spinner,
    Boatwright,
    Joiner,
}

impl Trade {
    pub const ALL: [Trade; 8] = [
        Trade::Cooper,
        Trade::Tanner,
        Trade::NetMaker,
        Trade::Ropemaker,
        Trade::Potter,
        Trade::Spinner,
        Trade::Boatwright,
        Trade::Joiner,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Trade::Cooper => "cooper",
            Trade::Tanner => "tanner",
            Trade::NetMaker => "net_maker",
            Trade::Ropemaker => "ropemaker",
            Trade::Potter => "potter",
            Trade::Spinner => "spinner",
            Trade::Boatwright => "boatwright",
            Trade::Joiner => "joiner",
        }
    }

    pub fn of(name: &str) -> Option<Trade> {
        Trade::ALL.into_iter().find(|t| t.name() == name)
    }

    /// The param it works under (NPC AI's `Craft::action`).
    pub fn param(self) -> &'static str {
        match self {
            Trade::Cooper => "hammer",
            Trade::Tanner => "scrape",
            Trade::NetMaker => "mend",
            Trade::Potter => "throw_pot",
            Trade::Spinner => "spin",
            Trade::Boatwright => "plane",
            Trade::Joiner | Trade::Ropemaker => "saw",
        }
    }

    /// Worked sitting.
    fn seated(self) -> bool {
        matches!(self, Trade::Potter | Trade::Spinner)
    }

    /// Its work heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Trade::Cooper => 50.0,
            Trade::Joiner | Trade::Ropemaker => 30.0,
            Trade::Boatwright => 26.0,
            Trade::Tanner => 18.0,
            Trade::Potter => 15.0,
            Trade::NetMaker => 10.0,
            Trade::Spinner => 9.0,
        }
    }
}

/// One stretch of work, or one moment, heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Craftwork {
    /// A stretch of the craft's work (for the rope walk the wheel and the yarn: `Twist`).
    Work(Trade),
    /// The ropemaker's wheel creaking round and the yarn hissing.
    Twist,
    /// A piece set by the wall.
    SetAside(Trade),
    /// The work carried out (or in) and set down.
    Carry(Trade),
}

impl Craftwork {
    fn cue(self) -> String {
        match self {
            Craftwork::Work(t) => format!("trade.work.{}", t.name()),
            Craftwork::Twist => "trade.twist".into(),
            Craftwork::SetAside(t) => format!("trade.set_aside.{}", t.name()),
            Craftwork::Carry(t) => format!("trade.carry.{}", t.name()),
        }
    }

    /// Its level in the mix, dB.
    fn gain_db(self) -> f32 {
        match self {
            Craftwork::Work(Trade::Cooper) => -9.0,
            Craftwork::Work(Trade::Tanner) => 2.0,
            Craftwork::Twist => 6.0,
            Craftwork::Work(Trade::Boatwright) => 5.0,
            Craftwork::Work(Trade::NetMaker) => 6.0,
            Craftwork::Work(Trade::Spinner) => 6.0,
            _ => 0.0,
        }
    }

    /// Heard within this, m.
    pub fn reach(self) -> f32 {
        match self {
            Craftwork::Work(t) => t.reach(),
            Craftwork::Twist => 22.0,
            Craftwork::SetAside(t) => t.reach().clamp(14.0, 30.0),
            Craftwork::Carry(_) => 22.0,
        }
    }
}

/// A short wooden knock.
fn knock(f: &mut Foley, rng: &mut Noise, at: f32, hz: f32, force: f32) {
    let fs = f.fs;
    f.strike(
        at,
        0.0012,
        force,
        modes(
            fs,
            hz * rng.range(0.92, 1.08),
            &[(1.0, 0.05, 1.0), (2.4, 0.03, 0.45), (4.1, 0.02, 0.25)],
        ),
    );
}

/// Noise through a band, grained: the stuff of scrapes, hisses and rustles.
#[allow(clippy::too_many_arguments)]
fn rasp(f: &mut Foley, at: f32, len: f32, hz: f32, q: f32, amp: f32, attack: f32, grains: f32) {
    let fs = f.fs;
    let b = f.burst(at, len, Biquad::bandpass(fs, hz, q), amp, attack);
    b.grains = grains;
}

/// A creak: stick-slip in wood.
fn creak(f: &mut Foley, rng: &mut Noise, at: f32, len: f32, hz: f32, force: f32) {
    let fs = f.fs;
    let rate = rng.range(40.0, 70.0);
    f.squeal(
        at,
        (len * rate) as u32,
        rate,
        force,
        modes(
            fs,
            hz * rng.range(0.9, 1.1),
            &[(1.0, 0.04, 1.0), (2.2, 0.025, 0.5), (3.9, 0.015, 0.25)],
        ),
    );
}

/// A stretch of a craft's work, and how long it lasts before the next (s, with its pause).
fn work(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, trade: Trade) -> f32 {
    let fs = f.fs;
    match trade {
        Trade::Cooper => {
            // The hammer on the hoop driver, the cask booming under it, then the driver moved.
            let blows = 6 + (rng.next_u32() % 5) as usize;
            let beat = rng.range(0.48, 0.6);
            let cask = rng.range(95.0, 130.0);
            for k in 0..blows {
                let t = k as f32 * beat + rng.range(-0.02, 0.02);
                let force = rng.range(0.7, 1.0);
                // Iron on iron: the hammer's face on the driver's head.
                f.strike(
                    t,
                    0.0004,
                    0.18 * force,
                    modes(
                        fs,
                        rng.range(1_900.0, 2_300.0),
                        &[(1.0, 0.06, 1.0), (2.76, 0.04, 0.4), (5.4, 0.02, 0.2)],
                    ),
                );
                // The hoop biting down the staves, and the cask.
                knock(f, rng, t + 0.004, 420.0, 0.35 * force);
                f.strike(
                    t + 0.006,
                    0.004,
                    0.5 * force,
                    modes(
                        fs,
                        cask,
                        &[(1.0, 0.18, 1.0), (1.6, 0.12, 0.5), (2.3, 0.07, 0.3)],
                    ),
                );
            }
            // The driver shifted round the hoop.
            let end = blows as f32 * beat;
            rasp(f, end + 0.2, 0.25, 1_200.0, 1.0, 0.03, 0.05, 0.5);
            end + rng.range(1.6, 3.0)
        }
        Trade::Tanner => {
            // The fleshing knife pushed down the hide over the beam, wet.
            let strokes = 3 + (rng.next_u32() % 3) as usize;
            let mut t = 0.0;
            for _ in 0..strokes {
                let len = rng.range(0.5, 0.75);
                if !rec.take(f, "scrape", t, 0.015, len) {
                    rasp(f, t, len, rng.range(1_400.0, 2_200.0), 0.7, 0.05, 0.12, 0.7);
                }
                // The wet of it.
                rasp(f, t + 0.05, len * 0.8, 700.0, 1.2, 0.03, 0.1, 0.9);
                t += len + rng.range(0.45, 0.7);
            }
            t + rng.range(1.0, 2.5)
        }
        Trade::NetMaker => {
            // The needle through a mesh, the twine drawn, the knot tugged tight.
            let knots = 2 + (rng.next_u32() % 3) as usize;
            let mut t = 0.0;
            for _ in 0..knots {
                rasp(
                    f,
                    t,
                    0.18,
                    rng.range(3_000.0, 4_200.0),
                    1.0,
                    0.03,
                    0.03,
                    0.4,
                );
                let pull = rng.range(0.3, 0.5);
                rasp(
                    f,
                    t + 0.25,
                    pull,
                    rng.range(1_600.0, 2_200.0),
                    2.5,
                    0.02,
                    0.3,
                    0.2,
                );
                knock(f, rng, t + 0.25 + pull, 900.0, 0.03);
                t += 0.25 + pull + rng.range(0.6, 1.1);
            }
            t + rng.range(0.5, 1.5)
        }
        Trade::Potter => {
            let len = rng.range(3.0, 3.5);
            // A potter at the wheel, recorded.
            if rec.take(f, "potter_wheel", 0.0, 0.03, len) {
                return len + rng.range(0.0, 0.3);
            }
            // The kick wheel: the foot's thump each turn, the wheel rumbling round ...
            let b = f.burst(0.0, len, Biquad::lowpass(fs, 140.0, 0.8), 0.06, 0.3);
            b.wobble = 1.4;
            let mut t = 0.1;
            while t < len - 0.2 {
                f.strike(
                    t,
                    0.006,
                    0.3,
                    modes(
                        fs,
                        rng.range(70.0, 90.0),
                        &[(1.0, 0.12, 1.0), (2.1, 0.06, 0.4)],
                    ),
                );
                t += rng.range(0.95, 1.2);
            }
            // ... and the wet clay squelching between the hands.
            let mut t = rng.range(0.2, 0.6);
            while t < len - 0.3 {
                let l = rng.range(0.3, 0.6);
                let b = f.burst(
                    t,
                    l,
                    Biquad::bandpass(fs, rng.range(500.0, 900.0), 1.0),
                    0.04,
                    0.15,
                );
                b.grains = 0.85;
                b.wobble = 4.0;
                t += l + rng.range(0.2, 0.6);
            }
            len
        }
        Trade::Spinner => {
            // The spindle flicked between finger and thumb ...
            knock(f, rng, 0.0, 1_400.0, 0.04);
            // ... whirring as it drops and spins, dying away ...
            let spin = rng.range(2.4, 3.2);
            let hz = rng.range(260.0, 360.0);
            let b = f.burst(0.02, spin, Biquad::bandpass(fs, hz, 6.0), 0.07, 0.02);
            b.glide = Some((hz, hz * 0.6, 6.0));
            b.wobble = 9.0;
            let b = f.burst(
                0.02,
                spin * 0.8,
                Biquad::bandpass(fs, 2_400.0, 1.5),
                0.012,
                0.02,
            );
            b.grains = 0.3;
            // ... and the yarn wound on.
            rasp(f, spin + 0.2, 0.6, 3_000.0, 1.2, 0.02, 0.2, 0.5);
            spin + 0.8 + rng.range(0.5, 1.5)
        }
        Trade::Boatwright => {
            // The plane hissing down a strake, a shaving curling off.
            let strokes = 3 + (rng.next_u32() % 3) as usize;
            let mut t = 0.0;
            for _ in 0..strokes {
                let len = rng.range(0.45, 0.7);
                let hz = rng.range(2_600.0, 3_600.0);
                let b = f.burst(t, len, Biquad::bandpass(fs, hz, 0.9), 0.06, 0.08);
                b.grains = 0.35;
                b.glide = Some((hz * 0.8, hz * 1.15, 0.9));
                // The iron biting in, and the sole knocked down for the next.
                knock(f, rng, t, 650.0, 0.06);
                knock(f, rng, t + len + 0.25, 500.0, 0.08);
                t += len + rng.range(0.55, 0.8);
            }
            t + rng.range(1.2, 2.5)
        }
        Trade::Joiner | Trade::Ropemaker => {
            // The saw in strokes, push and pull.
            let len = rng.range(3.5, 5.0);
            if !rec.take(f, "hand_saw", 0.0, 0.025, len) {
                let rate = rng.range(1.9, 2.4);
                let mut t = 0.0;
                let mut push = true;
                while t < len {
                    let l = 0.42 / rate * 2.0 * 0.45;
                    let hz = if push { 2_700.0 } else { 2_000.0 };
                    let b = f.burst(t, l, Biquad::bandpass(fs, hz, 1.3), 0.06, 0.2);
                    b.grains = 0.6;
                    push = !push;
                    t += 1.0 / rate;
                }
            }
            len + rng.range(2.0, 4.0)
        }
    }
}

/// The ropemaker's wheel and the twisting yarn: a stretch, and how long (s).
fn twist(f: &mut Foley, rng: &mut Noise) -> f32 {
    let len = rng.range(2.6, 3.4);
    let turn = rng.range(0.8, 1.0);
    let mut t = 0.0;
    while t < len {
        creak(f, rng, t, 0.3, 520.0, 0.04);
        knock(f, rng, t + 0.35, 300.0, 0.05);
        t += turn;
    }
    let fs = f.fs;
    let b = f.burst(0.0, len, Biquad::bandpass(fs, 3_200.0, 1.0), 0.015, 0.3);
    b.grains = 0.2;
    len
}

/// A piece set by the wall.
fn set_aside(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, trade: Trade) -> f32 {
    let fs = f.fs;
    match trade {
        Trade::Cooper => {
            // Rolled on its chime over the cobbles, then stood with a hollow boom.
            let b = f.burst(0.0, 0.9, Biquad::lowpass(fs, 380.0, 0.9), 0.08, 0.2);
            b.grains = 0.5;
            b.wobble = 6.0;
            f.strike(
                1.0,
                0.006,
                0.35,
                modes(
                    fs,
                    rng.range(95.0, 125.0),
                    &[(1.0, 0.22, 1.0), (1.6, 0.14, 0.5), (2.4, 0.08, 0.3)],
                ),
            );
            knock(f, rng, 1.0, 380.0, 0.25);
            1.8
        }
        Trade::Tanner => {
            // A wet hide slapped over the frame.
            if !rec.take(f, "flesh", 0.0, 0.015, 0.4) {
                rasp(f, 0.0, 0.06, 900.0, 0.7, 0.2, 0.001, 0.0);
            }
            rasp(f, 0.02, 0.3, 2_000.0, 0.8, 0.04, 0.02, 0.7);
            knock(f, rng, 0.05, 260.0, 0.1);
            0.8
        }
        Trade::NetMaker => {
            if !rec.take(f, "cloth", 0.0, 0.035, 0.5) {
                rasp(f, 0.0, 0.45, 2_200.0, 0.7, 0.04, 0.12, 0.5);
            }
            0.8
        }
        Trade::Potter => {
            // Unfired clay on a plank: a dull, soft knock.
            f.strike(
                0.0,
                0.005,
                0.18,
                modes(
                    fs,
                    rng.range(220.0, 300.0),
                    &[(1.0, 0.04, 1.0), (2.3, 0.02, 0.3)],
                ),
            );
            knock(f, rng, 0.01, 380.0, 0.08);
            0.6
        }
        Trade::Spinner => {
            knock(f, rng, 0.0, 1_100.0, 0.05);
            knock(f, rng, 0.07, 900.0, 0.03);
            0.5
        }
        Trade::Boatwright | Trade::Joiner => {
            if !rec.take(f, "wood_plank", 0.0, 0.015, 0.8) {
                knock(f, rng, 0.0, 240.0, 0.4);
                knock(f, rng, 0.09, 260.0, 0.2);
            }
            1.0
        }
        Trade::Ropemaker => {
            f.burst(0.0, 0.08, Biquad::lowpass(fs, 500.0, 0.7), 0.25, 0.004);
            creak(f, rng, 0.02, 0.2, 700.0, 0.02);
            0.6
        }
    }
}

/// The work carried out (or in) and set down: the trestle or stool knocked down, the work.
fn carry(f: &mut Foley, rng: &mut Noise, rec: &mut Rec, trade: Trade) -> f32 {
    if trade.seated() {
        // The stool down on the cobbles.
        knock(f, rng, 0.3, 520.0, 0.25);
        knock(f, rng, 0.36, 560.0, 0.15);
    } else {
        // The trestle's legs, one end then the other.
        knock(f, rng, 0.2, 300.0, 0.35);
        knock(f, rng, 0.55, 320.0, 0.3);
        rasp(f, 0.6, 0.2, 900.0, 1.0, 0.03, 0.05, 0.6);
    }
    let len = set_aside(f, rng, rec, trade);
    len.max(1.2)
}

/// One stretch or moment of craftwork, and how long before the next stretch (s).
pub(crate) fn trade_sound(
    fs: f32,
    what: Craftwork,
    seed: u64,
    recordings: &mut Recordings,
    wait: bool,
) -> (Foley, f32) {
    let mut rng = Noise::new(seed | 1);
    let mut f = Foley::new(fs, Noise::new(seed ^ 0x5452_4144));
    let mut rec = Rec {
        recordings,
        wait,
        rng: Noise::new(seed ^ 0x4352_4146),
    };
    let len = match what {
        Craftwork::Work(t) => work(&mut f, &mut rng, &mut rec, t),
        Craftwork::Twist => twist(&mut f, &mut rng),
        Craftwork::SetAside(t) => set_aside(&mut f, &mut rng, &mut rec, t),
        Craftwork::Carry(t) => carry(&mut f, &mut rng, &mut rec, t),
    };
    f.last(len.min(8.0) + 0.3);
    (f, len)
}

/// A go carried out this recently stands for the `craft_out` that follows it, s (NPC AI's
/// `SET_S` is well under this).
pub const CARRIED_S: f64 = 8.0;

/// A worker out at its craft.
struct Worker {
    trade: Trade,
    /// Out before its door (from `craft_out` to `craft_in`).
    out: bool,
    /// When its next stretch of work starts.
    next: f64,
    /// The rope walk's wheel, while twisting.
    wheel: Option<(DVec3, f64)>,
    /// When its work was last heard carried out or in.
    carried: f64,
}

/// The craftspeople out of doors, by worker.
#[derive(Resource, Default)]
pub struct TradesOut {
    workers: HashMap<Entity, Worker>,
    played: u64,
}

impl TradesOut {
    /// Whether `who` is a cooper (its `hammer` is the hoop driver's, not an anvil's).
    pub fn is_cooper(&self, who: Entity) -> bool {
        self.workers
            .get(&who)
            .is_some_and(|w| w.trade == Trade::Cooper && w.out)
    }

    /// Whether `who` has its work out before its door (so a `take_in` is the work's).
    pub fn is_out(&self, who: Entity) -> bool {
        self.workers.get(&who).is_some_and(|w| w.out)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn trade_sounds(
    mut audio: ResMut<Audio>,
    settings: Res<AudioSettings>,
    time: Res<Time>,
    mut stories: MessageReader<StoryEvent>,
    mut triggers: MessageReader<AnimationTrigger>,
    bodies: Query<(Entity, &GlobalTransform, Option<&AnimationParams>)>,
    mut state: ResMut<TradesOut>,
    mut recordings: ResMut<Recordings>,
    mut cues: MessageWriter<AudioCue>,
) {
    let now = time.elapsed_secs_f64();
    let st = &mut *state;
    // What is heard, and the worker whose stretch of work it is.
    let mut moments: Vec<(DVec3, Craftwork, Option<Entity>)> = Vec::new();
    let mut gone_in: Vec<Entity> = Vec::new();
    // The work before the worker, at its hands.
    let place = |t: &GlobalTransform, trade: Trade| -> DVec3 {
        let f = t.forward().as_dvec3();
        let up = if trade.seated() { 0.5 } else { 0.85 };
        t.translation() + DVec3::new(f.x, 0.0, f.z) * 0.7 + DVec3::Y * up
    };
    for s in stories.read() {
        // A fisher's net hung on the rack (NPC AI's `catch.rs`) is mended there under the
        // net maker's param: heard as the net maker's work, not out before a door.
        if s.kind == "net_hung"
            && let Some(who) = s.actor
        {
            st.workers.entry(who).or_insert(Worker {
                trade: Trade::NetMaker,
                out: false,
                next: now + 1.0,
                wheel: None,
                carried: f64::NEG_INFINITY,
            });
            continue;
        }
        let (Some(who), Some(trade)) = (s.actor, Trade::of(&s.item)) else {
            continue;
        };
        if !matches!(s.kind.as_str(), "craft_out" | "craft_made" | "craft_in") {
            continue;
        }
        let w = st.workers.entry(who).or_insert(Worker {
            trade,
            out: false,
            next: now + 1.0,
            wheel: None,
            carried: f64::NEG_INFINITY,
        });
        w.trade = trade;
        match s.kind.as_str() {
            "craft_in" => gone_in.push(who),
            kind => {
                // The last go out set down: heard here when its goes were not (a worker's
                // first day out, before anything named its craft).
                if kind == "craft_out"
                    && !w.out
                    && now - w.carried > CARRIED_S
                    && let Ok((_, at, _)) = bodies.get(who)
                {
                    w.carried = now;
                    moments.push((place(at, trade), Craftwork::Carry(trade), None));
                }
                w.out = true;
            }
        }
    }
    for t in triggers.read() {
        let Some(w) = st.workers.get_mut(&t.entity) else {
            continue;
        };
        let what = match t.name.as_str() {
            "set_aside" | "set_aside_left" => Craftwork::SetAside(w.trade),
            // NPC AI's goes carrying the work out (`set_out`, before its `craft_out`: a worker
            // known from an earlier day) and back in (`pack_in`, before its `craft_in`).
            "set_out" => Craftwork::Carry(w.trade),
            "pack_in" | "lay_out" | "take_in" if w.out => Craftwork::Carry(w.trade),
            _ => continue,
        };
        if matches!(what, Craftwork::Carry(_)) {
            w.carried = now;
        }
        if let Ok((_, at, _)) = bodies.get(t.entity) {
            moments.push((place(at, w.trade), what, None));
        }
    }
    for who in gone_in {
        if let Some(w) = st.workers.get_mut(&who) {
            w.out = false;
        }
    }
    // At work: a stretch at a time while its param is up.
    for (e, w) in st.workers.iter_mut() {
        let Ok((_, t, Some(p))) = bodies.get(*e) else {
            continue;
        };
        let twisting = w.trade == Trade::Ropemaker && p.get("twist_rope") > 0.5;
        if twisting {
            let wheel = match w.wheel {
                Some((wheel, last)) if now - last < WHEEL_KEPT_S => wheel,
                _ => t.translation(),
            };
            w.wheel = Some((wheel, now));
        }
        let working = p.get(w.trade.param()) > 0.5;
        if !working && !twisting {
            w.next = w.next.max(now + 0.4);
            continue;
        }
        if now < w.next {
            continue;
        }
        // Until its length is known, below.
        w.next = now + 4.0;
        match (twisting, w.wheel) {
            (true, Some((wheel, _))) => {
                moments.push((wheel + DVec3::Y * 0.9, Craftwork::Twist, Some(*e)));
            }
            _ => moments.push((place(t, w.trade), Craftwork::Work(w.trade), Some(*e))),
        }
    }
    st.workers.retain(|e, _| bodies.contains(*e));
    if !audio.is_running() || !settings.trades {
        return;
    }
    let ears = audio.listener_position();
    let fs = audio.sample_rate();
    let wait = audio.is_offline();
    // The nearest few stretches of work; the moments always.
    let near = |m: &(DVec3, Craftwork, Option<Entity>)| m.0.distance(ears);
    moments.sort_by(|a, b| {
        (a.2.is_some(), near(a))
            .partial_cmp(&(b.2.is_some(), near(b)))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut stretches = 0;
    for (p, what, worker) in moments {
        if p.distance(ears) > f64::from(what.reach()) {
            continue;
        }
        if worker.is_some() {
            stretches += 1;
            if stretches > MOST_AT_ONCE {
                continue;
            }
        }
        st.played += 1;
        let seed = 0x5452_0000 ^ st.played.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (f, len) = trade_sound(fs, what, seed, &mut recordings, wait);
        if let Some(w) = worker.and_then(|e| st.workers.get_mut(&e)) {
            w.next = now + f64::from(len);
        }
        let id = audio.play_boxed(
            Box::new(f),
            PlayOptions::at(p)
                .range(1.5, what.reach())
                .gain_db(what.gain_db() + 3.0)
                .reverb(0.2)
                .outdoors(),
        );
        if !id.is_none() && !matches!(what, Craftwork::Twist) {
            cues.write(AudioCue {
                voice: id,
                position: Some(p),
                name: what.cue(),
                loudness: 0.15,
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
    fn every_craft_and_moment_is_heard_and_none_clip() {
        let mut rec = Recordings::default();
        let mut all = vec![Craftwork::Twist];
        for t in Trade::ALL {
            all.extend([
                Craftwork::Work(t),
                Craftwork::SetAside(t),
                Craftwork::Carry(t),
            ]);
        }
        for what in all {
            let (mut f, len) = trade_sound(FS, what, 5, &mut rec, false);
            assert!(len > 0.3 && len < 12.0, "{what:?} {len}");
            let mut buf = vec![0.0f32; (9.0 * FS) as usize];
            let n = f.fill(&mut buf);
            let peak = buf[..n].iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.003 && peak < 0.99, "{what:?} {peak}");
        }
    }

    #[test]
    fn every_craft_is_known_by_its_name_and_its_param_is_the_npc_ais() {
        for t in Trade::ALL {
            assert_eq!(Trade::of(t.name()), Some(t));
        }
        assert_eq!(Trade::Cooper.param(), "hammer");
        assert_eq!(Trade::Potter.param(), "throw_pot");
        assert!(Trade::Cooper.reach() > Trade::Spinner.reach());
    }
}
