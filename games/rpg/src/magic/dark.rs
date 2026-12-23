//! `--spells-dark <dir>`: light in the dark, filmed (magic round 22). The game plays itself,
//! headless, on a fixed clock (`--headless --yard --origin <id> --spells-dark <dir>
//! [--spells-fps 12] [--spells-plain] [--spells-shot den | fold | barrow]`), in three shots
//! cut together:
//!
//! 1. **The Hollowfang den by night.** A Candle kindled in the mouth, the walk in, and a
//!    Firefly thrown down the throat that sticks over the low passage and lights it.
//! 2. **The sheepfold by night.** The pack comes for the sheep: a Firefly sticks on a wolf, a
//!    Daybreak sends the pack running, and a second Firefly goes off into the dark on another.
//! 3. **The Barrows' Hall of Shields.** The Candle shows the pressure plate's seams, the six
//!    soldiers rise, a Daybreak burns and turns them.
//!
//! `--spells-plain` is the same walk as the game was: no spells, and a lantern in the hand.
//!
//! `--spells-shot storm` is round 24's shot, by day (it is not among the three unless asked
//! for): the sheepfold in the evening sun, Call storm, the pack soaked, Chain lightning and the
//! sky's own bolts, Clear skies. Its plain film is the same fight under the same clear sky
//! with the same Chain lightning, and no word to the weather.
//!
//! `--spells-shot wakes` is round 26's shot: a necromancer on the fold's meadow at dusk. It
//! raises its dead between itself and the hero, the hero cuts them down with a burning
//! blade, the thread from the necromancer's hand knits them and they stand again, a
//! Daybreak burns them and scatters the bones that lie, and with the necromancer its dead
//! fall for good. Its plain film is the same fight against the game as it was: every foe
//! that cast was a hexer. `--spells-shot tempest` is the same round's stormcaller, by the
//! fold in the evening sun.
//!
//! `--spells-shot learns` is round 28's shot (`--origin valley_hand`): a farm hand who has
//! never cast anything, and a bandit hexer whose bolts are lessons. Burnt once, the hero
//! understands Fire and a Spark comes to the bar; struck twice by frost, a Rime. Both go
//! back. `--spells-shot shelf` and `company` are the high spells the same round puts in the
//! book, against a war band. `SPELLS_SCRIPT=<file>` reads a shot's
//! staging from a file ([`scripted`]), so a trial of new beats needs no build.
//! It writes `NNNNN.png` and `film.json` (what was cast and what it did, and twice a second
//! where the hero and every foe stood, their health, and the lights that burned).
//!
//! The hero is walked by [`Walk`], which writes the movement module's `MoveIntent` as the
//! keys would (after the player's input, before the step), so the body walks on its own legs.

use std::path::PathBuf;

use engine::core::app::AppExit;
use engine::core::time::TimeSource;
use engine::prelude::*;
use engine::world::{DamageEvent, MoveIntent};
use engine_magic::foe::{FoeCaster, Vocation};
use engine_magic::light::SpellLight;
use engine_magic::summon::Minion;
use engine_magic::undead::{KNIT_TIMES, Knits, Pile};
use engine_magic::{Casting, MagicCaster, MagicSet, SpellHit, Vitality};
use engine_movement::MovementSet;
use engine_movement::camera::PilotCamera;
use engine_npc::NpcVitals;
use engine_rpg::Vitals;
use engine_rpg::dungeons::Trap;
use serde_json::{Value, json};

use super::film::{self, Scripted};
use crate::barrow::{self, BarrowDead};
use crate::cave::{self, CaveFoe};
use crate::flow::{self, hero};
use crate::{Phase, sheepfold, stage};

/// The den the first shot is in.
const DEN: &str = "hollowfang_den";

/// Where a shot is: its own frame, and its foes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Den,
    /// The sheepfold: its middle, on the ground, in the farm's axes.
    Fold,
    Barrow,
    /// The Valley's lake: the bank beside its jetty, -z out over the water.
    Lake,
}

/// What a cast is aimed at.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Aim {
    /// A point of the place's frame.
    At([f32; 3]),
    /// The nearest of the place's foes still standing (else straight ahead).
    Foe,
    /// The foe that casts ([`Do::Mage`]) while it stands, else as [`Aim::Foe`].
    Caster,
}

/// One thing the hero does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Do {
    /// A spell on the bar, its key down for this long, aimed.
    Cast(&'static str, f32, Aim),
    /// A Candle, unless one burns already (cast again it would go out).
    Candle,
    /// Walk to this point of the frame (x, z).
    Walk([f32; 2]),
    /// Run there.
    Run([f32; 2]),
    /// Look at this point of the frame.
    Look([f32; 3]),
    /// Look at the nearest foe, and keep looking.
    Watch,
    /// A pack is sent at the fold now: how many wolves, and from where (the frame).
    Pack(u32, [f32; 3]),
    /// One cut with the weapon in the hand, where the hero faces.
    Swing,
    /// Go at the nearest foe and cut at it when in reach, until told to stop (`false`).
    Charge(bool),
    /// A foe that casts is brought and goes for the hero: its calling's key, its level, and
    /// where it stands (the frame). In the plain film it is a hexer, as every caster was.
    Mage(&'static str, u32, [f32; 3]),
    /// Look at the nearest pile of bones while one lies (else as [`Do::Watch`]).
    Bones,
    /// As [`Do::Charge`], at the foe that casts while it stands, whoever is nearer.
    Hunt,
    /// The hero drinks one of this (a healing potion in the middle of a fight, as a player
    /// would).
    Drink(&'static str),
    /// As [`Do::Mage`], and the same foe in the plain film: the shot is about the hero.
    Foe(&'static str, u32, [f32; 3]),
    /// The first of these spells that is on the bar, tapped at the aim: what a hero who has
    /// just learnt a spell reaches for, and the plain film's hero the old one.
    Best(&'static [&'static str], Aim),
    /// Every foe brought so far goes for the hero (a pack sent at the fold is after the sheep,
    /// and runs from an armed man unless it is told otherwise).
    Fight,
}

/// When a beat is played.
#[derive(Debug, Clone, Copy, PartialEq)]
enum When {
    /// This many seconds into the shot.
    At(f32),
    /// Once a foe still standing is this near, m (the hero answers what they see), or this
    /// many seconds into the shot at the latest.
    Near(f32, f32),
    /// This long after the beat before it.
    After(f32),
    /// Once this many piles of bones lie, or this many seconds into the shot at the latest.
    Piles(u32, f32),
    /// Once one of the fallen dead has stood up again, or this many seconds into the shot at
    /// the latest.
    Risen(f32),
    /// Once this spell is on the hero's bar (learnt in the shot), or this many seconds into
    /// the shot at the latest.
    Knows(&'static str, f32),
    /// Once nothing a foe raised or called stands (only the foes brought for the shot are
    /// left), or this many seconds into the shot at the latest.
    Clear(f32),
    /// Once no foe stands at all, or this many seconds into the shot at the latest: a shot
    /// ends on its last kill, however long the fight took this time.
    Dead(f32),
    /// Once a foe's spell is marked on the ground and this far gathered (0 to 1: the hero
    /// answers the mark they see), or this many seconds into the shot at the latest.
    Tell(f32, f32),
}

/// One shot of the film.
#[derive(Debug, Clone, Copy)]
struct Shot {
    place: Place,
    /// Where the hero's feet start and the point they face, in the frame.
    start: [f32; 3],
    face: [f32; 3],
    /// It runs at most this long, s ...
    secs: f32,
    /// ... and ends this long after its last beat was played.
    tail: f32,
    /// The camera: its boom (m), how far over the right shoulder (m), its pitch (radians).
    camera: [f32; 3],
    /// A pack sent at the fold as the shot begins: how many wolves, and from where (the frame).
    pack: Option<(u32, [f32; 3])>,
    beats: &'static [(When, Do)],
    /// The hour it is filmed at.
    hour: f64,
    /// The weather it begins in, set at once (a preset of the weather module's); "" leaves
    /// the weather alone.
    weather: &'static str,
    /// What the hero knows for it, and the bar.
    kit: &'static Kit,
    /// The spells still cast in the plain film. None: the plain film is the game as it was,
    /// no spells and a lantern. Some: the same fight with these and without the rest.
    plain_casts: &'static [&'static str],
    /// Items given and taken in hand for it, in the plain film too (a sword).
    arms: &'static [&'static str],
}

/// What the hero is given for a shot: skills trained up to these levels, effects learnt, and
/// the bar, slot 1 on.
#[derive(Debug, Clone, Copy)]
struct Kit {
    train: &'static [(&'static str, u32)],
    learn: &'static [&'static str],
    bar: [&'static str; 8],
    /// What the hero learns in the shot is said on the screen ([`Lessons`]).
    lessons: bool,
    /// The plain film's bar, where it is not the same one: the book as it was.
    plain_bar: &'static [&'static str],
    /// The pool is filled before every cast: the shot is about what the spells do, not
    /// about what a pool holds.
    tireless: bool,
    /// The hero's character level, by deeds granted before the shot (0: as training leaves
    /// it). A spell's power follows the caster's level, far more than a school's skill: the
    /// high shelf in the hands of a level 24 does a tenth of what it does at 55.
    level: u32,
}

/// A film in which the spellbook speaks: what the hero learns in it is the story, so an
/// effect understood and a spell taken up are said on the screen as in play (round 28).
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct Lessons;

/// The den: in at the mouth and a few steps down the throat, the low passage to the bone
/// pit ahead on the left. (The throat is under three meters wide: the camera stays close
/// behind, or the rock pushes it into the hero's back.)
const DEN_SHOT: Shot = Shot {
    place: Place::Den,
    start: [0.4, 0.0, 14.6],
    face: [0.0, 1.2, 8.5],
    secs: 12.0,
    tail: 2.4,
    camera: [2.0, 0.3, -0.1],
    pack: None,
    beats: &[
        (When::At(0.9), Do::Candle),
        (When::At(2.4), Do::Walk([0.2, 11.4])),
        (
            When::At(4.8),
            Do::Cast("firefly", 0.0, Aim::At([-1.7, 2.1, 6.5])),
        ),
        (When::After(0.9), Do::Look([-1.0, 1.5, 7.0])),
        (When::After(0.8), Do::Walk([-0.2, 9.4])),
    ],
    hour: HOUR,
    weather: "",
    kit: &LIGHT_KIT,
    plain_casts: &[],
    arms: &[],
};

/// The fold: the hero a few steps outside the ring the pack runs, looking in over it at the
/// fold and the farm behind (the staging of round 20's evening, by night).
const FOLD_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [27.5, 0.0, 0.0],
    face: [0.0, 1.0, 0.0],
    secs: 11.0,
    tail: 3.0,
    camera: [3.4, 1.5, -0.1],
    pack: Some((3, [22.0, 0.0, -1.3])),
    beats: &[
        (When::At(0.5), Do::Candle),
        (When::At(1.6), Do::Cast("firefly", 0.0, Aim::Foe)),
        (When::After(2.2), Do::Cast("daybreak", 0.0, Aim::Foe)),
        (When::After(0.9), Do::Watch),
    ],
    hour: HOUR,
    weather: "",
    kit: &LIGHT_KIT,
    plain_casts: &[],
    arms: &[],
};

/// The barrow: in at the hall's north end and down its west side as the Candle kindles (it
/// finds the plate from three steps off), past the plate, where the dead rise from the alcoves
/// on both sides; a Daybreak in the middle of the hall, and a Firefly on one of them as it
/// runs. (The view is over the left shoulder: the hero walks by the wall, and over the right
/// the wall's shields fill the picture.)
const BARROW_SHOT: Shot = Shot {
    place: Place::Barrow,
    start: [0.95, 0.06, 14.9],
    face: [0.6, 1.2, 5.0],
    secs: 13.0,
    tail: 2.8,
    camera: [2.1, -0.45, -0.08],
    pack: None,
    beats: &[
        (When::At(0.3), Do::Candle),
        (When::At(1.6), Do::Walk([0.95, 10.0])),
        (When::Near(4.5, 7.5), Do::Look([0.0, 1.0, 7.0])),
        // Over the middle of the six, a step ahead: one in the hall behind is in its reach,
        // and one still in its alcove (the second on the left) is in its sight through the
        // alcove's mouth. (Further up the hall, trial 5, it missed both, and they came on.)
        // Cast as they step out, while the nearest is two metres off: a struck body's limbs
        // go physical as it flinches, and one within a metre got a foot under the hero's
        // feet, which movement took for a deck and threw the hero down the hall with.
        (
            When::After(0.35),
            Do::Cast("daybreak", 0.0, Aim::At([0.3, 0.0, 9.2])),
        ),
        // One onto the soldier that cowers in its alcove, the second on the left (it carries
        // it), and one down the hall onto the floor where the others ran, to light where
        // they have gone. (Aimed level it flew the hall's length and on into the Kings' Rest.)
        (
            When::After(1.9),
            Do::Cast("firefly", 0.0, Aim::At([-2.1, 0.9, 8.7])),
        ),
        (
            When::After(1.3),
            Do::Cast("firefly", 0.0, Aim::At([0.2, 0.0, -3.5])),
        ),
    ],
    hour: HOUR,
    weather: "",
    kit: &LIGHT_KIT,
    plain_casts: &[],
    arms: &[],
};

/// The storm (round 24): the hero by the fold in the evening sun, the pack not yet come. Call
/// storm at the meadow the pack will cross: the sky closes over the next six seconds, and as
/// the storm arrives its bolts come down on the wolves there. The pack is soaked within two
/// seconds of the rain; Chain lightning at the nearest leaps through the soaked (water
/// carries it half as far again) and the sky answers the blow with a bolt of its own. Then
/// Clear skies, and the low sun comes back over wet grass. (The view is the fold shot's, looking in over the
/// ring at the fold and the farm behind.)
const STORM_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [27.5, 0.0, 0.0],
    face: [0.0, 1.0, 0.0],
    secs: 27.0,
    tail: 9.0,
    camera: [3.8, 1.5, -0.16],
    pack: None,
    beats: &[
        (When::At(1.0), Do::Look([14.0, 9.0, -3.0])),
        (
            When::At(2.0),
            Do::Cast("call_storm", 0.0, Aim::At([15.0, 0.0, -3.0])),
        ),
        // The pack comes in across the meadow, from the edge of the picture, as the sky
        // closes: the storm's bolts find it there.
        (When::At(5.0), Do::Pack(4, [14.0, 0.0, -17.0])),
        // The view turns to the pack a moment before the storm is overhead.
        (When::At(7.0), Do::Watch),
        // Once the rain has had them a few seconds.
        (When::At(12.5), Do::Cast("chain_lightning", 0.0, Aim::Foe)),
        (When::After(3.0), Do::Look([10.0, 12.0, 0.0])),
        (
            When::After(0.6),
            Do::Cast("clear_skies", 0.0, Aim::At([12.0, 0.0, 0.0])),
        ),
        (When::After(2.5), Do::Look([0.0, 3.0, 0.0])),
    ],
    hour: 17.0,
    weather: "partly_cloudy",
    kit: &STORM_KIT,
    plain_casts: &["chain_lightning"],
    arms: &[],
};

/// Snowfall, for a still (`--spells-shot snow`, a few frames a second will do): the same
/// place under a grey afternoon, hail where the hero points and snow over the farm.
const SNOW_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [27.5, 0.0, 0.0],
    face: [0.0, 1.0, 0.0],
    secs: 20.0,
    tail: 15.0,
    camera: [3.8, 1.5, -0.16],
    pack: None,
    beats: &[
        (When::At(1.0), Do::Look([14.0, 7.0, -3.0])),
        (
            When::At(2.0),
            Do::Cast("snowfall", 0.0, Aim::At([15.0, 0.0, -3.0])),
        ),
        (When::After(3.0), Do::Look([0.0, 3.0, 0.0])),
    ],
    hour: 15.0,
    weather: "overcast",
    kit: &STORM_KIT,
    plain_casts: &[],
    arms: &[],
};

/// Call mist, for a still (`--spells-shot mist`): the evening meadow, and the mist rising
/// over it until the fold is a shape and the farm behind it is gone.
const MIST_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [27.5, 0.0, 0.0],
    face: [0.0, 1.0, 0.0],
    secs: 20.0,
    tail: 15.0,
    camera: [3.8, 1.5, -0.16],
    pack: None,
    beats: &[
        (When::At(1.0), Do::Look([14.0, 4.0, -3.0])),
        (
            When::At(2.0),
            Do::Cast("call_mist", 0.0, Aim::At([15.0, 0.0, -3.0])),
        ),
        (When::After(3.0), Do::Look([0.0, 2.0, 0.0])),
    ],
    hour: 17.0,
    weather: "partly_cloudy",
    kit: &STORM_KIT,
    plain_casts: &[],
    arms: &[],
};

/// The blades shot (round 25, `--spells-shot blades`): the fold at dusk, a sword in the hand.
/// Flame blade is cast on it and fire runs up the steel; two cuts in the air leave ribbons
/// of it. Two bandits come over the meadow with swords and the hero goes to meet them: a
/// parried cut still burns. Two more run in from the wood's edge to Frost blade, whose
/// cuts chill and whose cold steams on the burning ground, and a last two to Storm blade,
/// whose cuts stun. (Wolves came in the first staging; since then they flee an armed
/// hero, whatever they are told. The plain film is the same fight with plain steel: the
/// cuts leave nothing in the air, and most of them are parried.)
const BLADES_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [16.0, 0.0, -4.0],
    face: [14.0, 1.0, -17.0],
    secs: 48.0,
    tail: 4.0,
    camera: [3.0, 0.9, -0.12],
    pack: None,
    beats: &[
        (
            When::At(1.0),
            Do::Cast("flame_blade", 0.0, Aim::At([14.0, 1.0, -17.0])),
        ),
        (When::After(1.8), Do::Swing),
        (When::After(1.1), Do::Swing),
        (When::After(0.3), Do::Foe("bandit", 6, [12.0, 0.0, -22.0])),
        (When::After(0.1), Do::Foe("bandit", 6, [17.0, 0.0, -22.0])),
        (When::After(0.4), Do::Watch),
        (When::Near(7.0, 9.5), Do::Charge(true)),
        (When::At(13.0), Do::Foe("bandit", 6, [11.0, 0.0, -40.0])),
        (When::After(0.1), Do::Foe("bandit", 6, [18.0, 0.0, -39.0])),
        (When::At(17.6), Do::Charge(false)),
        (
            When::After(0.3),
            Do::Cast("frost_blade", 0.0, Aim::At([14.0, 1.0, -40.0])),
        ),
        (When::After(1.4), Do::Charge(true)),
        (When::At(26.5), Do::Foe("bandit", 2, [11.0, 0.0, -40.0])),
        (When::After(0.1), Do::Foe("bandit", 2, [18.0, 0.0, -39.0])),
        (When::At(29.8), Do::Charge(false)),
        (
            When::After(0.3),
            Do::Cast("storm_blade", 0.0, Aim::At([14.0, 1.0, -60.0])),
        ),
        (When::After(1.4), Do::Charge(true)),
        (When::Dead(46.0), Do::Watch),
    ],
    hour: 17.6,
    weather: "partly_cloudy",
    kit: &BLADES_KIT,
    plain_casts: &[],
    arms: &["arming_sword", "brigandine", "helm"],
};

/// The blades shot's kit: a spellblade, who puts the elements on a sword.
const BLADES_KIT: Kit = Kit {
    train: &[("evocation", 45), ("vitalism", 12)],
    learn: &["fire", "frost", "storm", "heal", "ward"],
    bar: [
        "flame_blade",
        "frost_blade",
        "storm_blade",
        "spark",
        "rime",
        "jolt",
        "mend",
        "kitchen_ward",
    ],
    lessons: false,
    plain_bar: &[],
    tireless: false,
    level: 22,
};

/// The meadow below the fold at dusk, and a necromancer on it (round 26). The hero meets
/// its dead with plain steel, and what the steel cuts down gets up again; then lights the
/// blade, since what falls burning stays down, and goes for the one who raised them. (The
/// plain film is the game as it was: a hexer, who raises nothing.)
const WAKES_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [16.0, 0.0, -4.0],
    face: [14.0, 1.0, -17.0],
    secs: 60.0,
    tail: 5.0,
    camera: [3.6, 0.9, -0.14],
    pack: None,
    beats: &[
        (
            When::At(0.4),
            Do::Mage("necromancer", 30, [14.0, 0.0, -24.0]),
        ),
        (When::At(1.0), Do::Watch),
        (When::Near(5.0, 11.0), Do::Charge(true)),
        (When::Piles(2, 24.0), Do::Bones),
        (When::After(0.6), Do::Drink("healing_potion")),
        (When::Risen(34.0), Do::Watch),
        (When::After(0.3), Do::Cast("flame_blade", 0.0, Aim::Foe)),
        (When::After(1.6), Do::Charge(true)),
        (When::After(3.0), Do::Watch),
        (When::Clear(36.0), Do::Watch),
    ],
    hour: 17.9,
    weather: "partly_cloudy",
    kit: &WAKES_KIT,
    plain_casts: &["flame_blade"],
    arms: &["arming_sword", "brigandine", "helm"],
};

/// A stormcaller on the meadow below the fold in the evening sun (round 26). It calls the
/// storm over the hero, and its lightning comes down on them. The storm is anyone's who
/// can speak to it: once both are soaked the hero's Chain lightning bites half as deep
/// again and draws the sky's own bolt down on the stormcaller, three times and it lies
/// there, and Clear skies takes its weather away. (It stood by the fold in the first
/// staging; a foe that casts takes cover now, and from the fold's walls it saw nobody to
/// cast at. The plain film is the game as it was: a hexer in the sunshine, and the same
/// lightning.)
const TEMPEST_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [16.0, 0.0, -4.0],
    face: [14.0, 1.0, -17.0],
    secs: 44.0,
    tail: 8.0,
    camera: [3.8, 1.5, -0.16],
    pack: None,
    beats: &[
        (
            When::At(0.4),
            Do::Mage("stormcaller", 10, [14.0, 0.0, -22.0]),
        ),
        (When::At(1.0), Do::Watch),
        (
            When::At(13.5),
            Do::Cast("chain_lightning", 0.0, Aim::Caster),
        ),
        (When::After(2.0), Do::Drink("healing_potion")),
        (
            When::After(2.2),
            Do::Cast("chain_lightning", 0.0, Aim::Caster),
        ),
        (
            When::After(4.2),
            Do::Cast("chain_lightning", 0.0, Aim::Caster),
        ),
        (When::After(2.2), Do::Look([14.0, 14.0, -16.0])),
        (
            When::After(0.6),
            Do::Cast("clear_skies", 0.0, Aim::At([14.0, 0.0, -12.0])),
        ),
        (When::After(2.5), Do::Look([14.0, 3.0, -16.0])),
    ],
    hour: 17.0,
    weather: "partly_cloudy",
    kit: &TEMPEST_KIT,
    plain_casts: &["jolt", "chain_lightning"],
    arms: &[],
};

/// The Valley's lake at the day's end (round 27). Frost on water stays: a bolt leaves a
/// stepping stone, a wave lays a road twenty paces out, a thrown ball a floe at its end. The
/// hero crosses on them, goes on over open water with the cold round them freezing it
/// underfoot, and burns the road behind. (The plain film is the game as it was: the same
/// frost bolt leaves nothing on the lake, and the way across is through the water.)
const ICE_SHOT: Shot = Shot {
    place: Place::Lake,
    start: [0.0, 0.0, 2.5],
    face: [0.0, 0.5, -30.0],
    secs: 40.0,
    tail: 9.0,
    camera: [5.2, 1.2, -0.24],
    pack: None,
    beats: &[
        // A bolt of frost leaves one stepping stone; the wave lays a road.
        (
            When::At(0.8),
            Do::Cast("rime", 0.0, Aim::At([-3.0, 0.0, -7.0])),
        ),
        (
            When::After(2.0),
            Do::Cast("frozen_road", 0.0, Aim::At([0.0, 0.0, -30.0])),
        ),
        (When::After(2.6), Do::Run([0.0, -19.0])),
        (
            When::After(5.5),
            Do::Cast("ice_floe", 0.0, Aim::At([0.5, 0.0, -22.5])),
        ),
        (When::After(2.2), Do::Run([0.5, -23.5])),
        // Out on the floe: the road behind is burnt away.
        (When::After(2.6), Do::Look([0.0, 0.0, -12.0])),
        (
            When::After(0.7),
            Do::Cast("spark", 0.0, Aim::At([0.0, 0.1, -13.0])),
        ),
        (
            When::After(1.8),
            Do::Cast("spark", 0.0, Aim::At([0.0, 0.1, -6.0])),
        ),
        // And on over open water, the lake freezing under each step. (Last: a spark thrown
        // from inside one's own cold goes up in steam at the hand.)
        (When::After(2.2), Do::Look([4.0, 0.5, -45.0])),
        (
            When::After(0.5),
            Do::Cast("frost_step", 0.0, Aim::At([4.0, 0.0, -45.0])),
        ),
        (When::After(1.2), Do::Walk([5.0, -44.0])),
    ],
    hour: 16.6,
    weather: "partly_cloudy",
    kit: &ICE_KIT,
    plain_casts: &["rime"],
    arms: &[],
};

/// The ice shot's kit: an evoker of the cold, with a spark for what the cold made.
const ICE_KIT: Kit = Kit {
    train: &[("evocation", 60)],
    learn: &["frost", "fire", "storm"],
    bar: [
        "rime",
        "ice_floe",
        "frozen_road",
        "frost_step",
        "spark",
        "flame_jet",
        "frost_wall",
        "jolt",
    ],
    lessons: false,
    plain_bar: &[],
    tireless: false,
    level: 0,
};

/// The wakes shot's kit: a spellblade with the day in one hand.
const WAKES_KIT: Kit = Kit {
    train: &[("evocation", 55), ("illusion", 55), ("vitalism", 12)],
    learn: &["fire", "light", "heal", "ward"],
    bar: [
        "flame_blade",
        "daybreak",
        "spark",
        "flame_jet",
        "candle",
        "firefly",
        "mend",
        "kitchen_ward",
    ],
    lessons: false,
    plain_bar: &[],
    tireless: false,
    level: 30,
};

/// The wakes shot's dice: the same necromancer in every run of it.
const WAKES_SEED: u32 = 4126;

/// The night shots' kit: the lights, and a little of what any hedge mage has.
const LIGHT_KIT: Kit = Kit {
    train: &[("illusion", 55), ("evocation", 27), ("vitalism", 12)],
    learn: &["light", "fire", "heal", "ward"],
    bar: [
        "candle",
        "firefly",
        "daybreak",
        "spark",
        "soothe",
        "mend",
        "kitchen_ward",
        "flame_jet",
    ],
    lessons: false,
    plain_bar: &[],
    tireless: false,
    level: 0,
};

/// The storm shot's kit: a storm mage who can speak to the sky.
const STORM_KIT: Kit = Kit {
    train: &[("evocation", 55), ("illusion", 40), ("vitalism", 12)],
    learn: &["storm", "frost", "light", "veil", "fire", "heal"],
    bar: [
        "call_storm",
        "chain_lightning",
        "clear_skies",
        "jolt",
        "snowfall",
        "call_mist",
        "mend",
        "spark",
    ],
    lessons: false,
    plain_bar: &[],
    tireless: false,
    level: 0,
};

/// The storm kit in the hands of a mage of level 20: a stormcaller's weather is rescaled by
/// the rules now, and kills a beginner in ten seconds.
const TEMPEST_KIT: Kit = Kit {
    level: 20,
    ..STORM_KIT
};

/// The meadow below the fold on a bright afternoon, a bandit hexer on it, and a farm hand
/// who has never cast anything (round 28; run it with `--origin valley_hand`). The hexer's
/// bolts are the lessons. Fire asks nothing of anyone who has felt it: the first burn is
/// Fire understood and a Spark on the first key, and the Spark goes back. Frost asks more:
/// struck twice, the hero understands it and a Rime comes to the bar. Then the sword. (The
/// plain film is the game as it was: the same bolts teach nothing, and the sword is all
/// there is.)
const LEARNS_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [16.0, 0.0, -4.0],
    face: [14.0, 1.0, -17.0],
    secs: 42.0,
    tail: 3.5,
    camera: [3.6, 0.9, -0.14],
    pack: None,
    beats: &[
        (When::At(0.4), Do::Foe("hexer", 4, [14.0, 0.0, -17.0])),
        (When::At(1.0), Do::Watch),
        (
            When::Knows("spark", 12.0),
            Do::Best(&["rime", "spark"], Aim::Caster),
        ),
        (When::After(2.2), Do::Best(&["rime", "spark"], Aim::Caster)),
        (When::After(2.2), Do::Best(&["rime", "spark"], Aim::Caster)),
        (When::After(1.0), Do::Drink("healing_potion")),
        (
            When::Knows("rime", 16.0),
            Do::Best(&["rime", "spark"], Aim::Caster),
        ),
        (When::After(2.2), Do::Best(&["rime", "spark"], Aim::Caster)),
        (When::After(1.0), Do::Drink("healing_potion")),
        (When::After(1.2), Do::Hunt),
        (When::Dead(30.0), Do::Watch),
    ],
    hour: 16.4,
    weather: "partly_cloudy",
    kit: &LEARNS_KIT,
    plain_casts: &[],
    arms: &["arming_sword"],
};

/// The learns shot's kit: nothing, and an empty bar for what the shot teaches.
const LEARNS_KIT: Kit = Kit {
    train: &[],
    learn: &[],
    bar: [""; 8],
    lessons: true,
    plain_bar: &[],
    tireless: false,
    level: 0,
};

/// The same meadow, a war band on it, and a master's battle magic (round 28's high shelf).
/// A necromancer sends its dead and two hexers throw fire. A sanctuary takes their bolts;
/// roots hold the dead and a fault opens under them; a meteor comes down on the
/// necromancer; a wall of fire and a rain of it for the hexers, a cage of bone for one of
/// them, and the hero blinks out of what is left. (The plain film is the game as it was: the
/// same master with the old book, whose top shelf was Chain lightning.)
const SHELF_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [16.0, 0.0, -4.0],
    face: [14.0, 1.0, -17.0],
    secs: 52.0,
    tail: 5.0,
    camera: [4.6, 1.2, -0.2],
    pack: None,
    beats: &[
        (
            When::At(0.4),
            Do::Mage("necromancer", 30, [14.0, 0.0, -26.0]),
        ),
        (When::At(0.5), Do::Foe("hexer", 12, [7.0, 0.0, -20.0])),
        (When::At(0.6), Do::Foe("hexer", 12, [21.0, 0.0, -21.0])),
        (When::At(0.7), Do::Foe("hexer", 12, [12.0, 0.0, -23.0])),
        (When::At(1.0), Do::Watch),
        (
            When::At(1.4),
            Do::Cast("sanctuary", 0.0, Aim::At([16.0, 0.0, -4.5])),
        ),
        (When::Near(11.0, 7.0), Do::Cast("entangle", 0.0, Aim::Foe)),
        (
            When::After(2.2),
            Do::Best(&["fault_line", "chain_lightning"], Aim::Foe),
        ),
        (
            When::After(2.8),
            Do::Best(&["meteor", "chain_lightning"], Aim::Caster),
        ),
        (
            When::After(2.4),
            Do::Mage("necromancer", 30, [14.0, 0.0, -29.0]),
        ),
        (When::After(0.1), Do::Foe("hexer", 12, [17.0, 0.0, -27.0])),
        (When::After(0.1), Do::Foe("hexer", 12, [11.0, 0.0, -27.0])),
        (When::After(0.1), Do::Foe("hexer", 12, [14.0, 0.0, -26.0])),
        (
            When::After(0.4),
            Do::Cast("wall_of_fire", 0.0, Aim::At([14.0, 0.0, -18.0])),
        ),
        (
            When::After(2.4),
            Do::Cast("sanctuary", 0.0, Aim::At([16.0, 0.0, -4.5])),
        ),
        (
            When::After(2.4),
            Do::Best(
                &["rain_of_fire", "chain_lightning"],
                Aim::At([14.0, 0.0, -14.0]),
            ),
        ),
        (When::After(4.5), Do::Cast("bone_prison", 0.0, Aim::Foe)),
        (
            When::After(2.6),
            Do::Best(&["meteor", "chain_lightning"], Aim::Foe),
        ),
        (
            When::After(3.6),
            Do::Cast("blink", 0.0, Aim::At([25.0, 0.0, 1.0])),
        ),
        (When::After(0.8), Do::Watch),
        (When::After(0.8), Do::Cast("fault_line", 0.0, Aim::Foe)),
        (When::After(2.6), Do::Cast("meteor", 0.0, Aim::Foe)),
    ],
    hour: 17.6,
    weather: "partly_cloudy",
    kit: &SHELF_KIT,
    plain_casts: &["chain_lightning"],
    arms: &[],
};

/// The shelf shot's kit: a master of four schools. (Skill opens the effects, and the book's
/// high spells follow; the plain film's hero has the same skill and the book as it was.)
const SHELF_KIT: Kit = Kit {
    train: &[
        ("evocation", 80),
        ("shaping", 80),
        ("vitalism", 55),
        ("necromancy", 45),
    ],
    learn: &["fire", "storm"],
    bar: [
        "sanctuary",
        "entangle",
        "fault_line",
        "meteor",
        "wall_of_fire",
        "rain_of_fire",
        "bone_prison",
        "blink",
    ],
    lessons: false,
    plain_bar: &[
        "chain_lightning",
        "flame_jet",
        "spark",
        "jolt",
        "call_storm",
    ],
    tireless: true,
    level: 55,
};

/// The same meadow, four hexers on it, and a master's company (round 28's high shelf).
/// Images of the hero step out beside them and take the first bolts; a dragon of bone is
/// called up and a gate to somewhere worse opens, and what lives there comes through; a
/// decoy draws the hexers' fire and one of them is turned on the rest; then a door through
/// space, and the hero steps out of the fight and comes back along their own last seconds.
/// (The plain film is the game as it was: the old book raised the dead and threw bone.)
const COMPANY_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [16.0, 0.0, -4.0],
    face: [14.0, 1.0, -17.0],
    secs: 52.0,
    tail: 4.0,
    camera: [4.6, 1.2, -0.2],
    pack: None,
    beats: &[
        (When::At(0.4), Do::Foe("hexer", 12, [14.0, 0.0, -24.0])),
        (When::At(0.5), Do::Foe("hexer", 12, [7.0, 0.0, -21.0])),
        (When::At(0.6), Do::Foe("hexer", 12, [21.0, 0.0, -22.0])),
        (When::At(0.7), Do::Foe("hexer", 12, [11.0, 0.0, -28.0])),
        (When::At(1.0), Do::Watch),
        (
            When::At(1.3),
            Do::Cast("sanctuary", 0.0, Aim::At([16.0, 0.0, -4.5])),
        ),
        (
            When::After(1.8),
            Do::Cast("mirror_image", 0.0, Aim::At([14.0, 1.0, -17.0])),
        ),
        (
            When::Near(11.0, 6.0),
            Do::Best(&["command", "bone_spear"], Aim::Foe),
        ),
        (
            When::After(3.0),
            Do::Best(&["bone_dragon", "raise_dead"], Aim::At([11.0, 0.0, -12.0])),
        ),
        (
            When::After(3.4),
            Do::Cast("hellgate", 0.0, Aim::At([19.0, 0.0, -12.0])),
        ),
        (
            When::After(1.5),
            Do::Mage("necromancer", 30, [14.0, 0.0, -30.0]),
        ),
        (When::After(0.1), Do::Foe("hexer", 12, [18.0, 0.0, -28.0])),
        (When::After(0.1), Do::Foe("hexer", 12, [9.0, 0.0, -28.0])),
        (When::After(0.1), Do::Foe("hexer", 12, [22.0, 0.0, -26.0])),
        (
            When::After(1.6),
            Do::Cast("sanctuary", 0.0, Aim::At([16.0, 0.0, -4.5])),
        ),
        (
            When::After(2.4),
            Do::Cast("decoy", 0.0, Aim::At([21.0, 0.0, -8.0])),
        ),
        (
            When::After(3.0),
            Do::Best(&["command", "bone_spear"], Aim::Foe),
        ),
        (
            When::After(3.0),
            Do::Cast("gate", 0.0, Aim::At([16.0, 0.0, -6.2])),
        ),
        (
            When::After(2.2),
            Do::Cast("gate", 0.0, Aim::At([27.0, 0.0, 1.0])),
        ),
        (When::After(1.8), Do::Walk([16.0, -7.2])),
        (When::After(2.6), Do::Watch),
        (When::After(0.2), Do::Cast("recall", 0.0, Aim::Foe)),
    ],
    hour: 17.6,
    weather: "partly_cloudy",
    kit: &COMPANY_KIT,
    plain_casts: &["raise_dead", "bone_spear"],
    arms: &[],
};

/// The company shot's kit: a master of what is called and what is not there.
const COMPANY_KIT: Kit = Kit {
    train: &[
        ("necromancy", 95),
        ("pactbinding", 65),
        ("illusion", 55),
        ("shaping", 60),
        ("domination", 50),
        ("vitalism", 55),
    ],
    learn: &["raise", "bone"],
    bar: [
        "mirror_image",
        "bone_dragon",
        "hellgate",
        "decoy",
        "command",
        "gate",
        "recall",
        "sanctuary",
    ],
    lessons: false,
    plain_bar: &["raise_dead", "bone_spear", "leech", "fetter", "dread"],
    tireless: true,
    level: 60,
};

// ---- round 29's shots: wind

/// The whirl shot (round 29, `--spells-shot whirl`): the meadow below the fold in the afternoon
/// sun, and four robbers coming over it. A cyclone is thrown to meet them: it walks out, takes all
/// four off their feet and turns them above the grass, leaning back. A fire bolt thrown into it and
/// the funnel burns, and what it holds burns with it. It lets its dead fall and throws the living
/// across the meadow when it ends. (The plain film is the game as it was: the same four, and fire
/// bolts.)
const WHIRL_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [16.0, 0.0, -4.0],
    face: [14.0, 1.0, -17.0],
    secs: 44.0,
    tail: 5.0,
    camera: [4.8, 1.4, -0.2],
    pack: None,
    beats: &[
        (When::At(0.5), Do::Foe("bandit", 6, [10.0, 0.0, -30.0])),
        (When::After(0.1), Do::Foe("bandit", 6, [14.0, 0.0, -31.0])),
        (When::After(0.1), Do::Foe("bandit", 6, [18.0, 0.0, -30.0])),
        (When::After(0.1), Do::Foe("bandit", 6, [22.0, 0.0, -31.0])),
        (When::After(0.3), Do::Watch),
        (When::Near(15.0, 6.0), Do::Cast("cyclone", 0.0, Aim::Foe)),
        (When::After(5.0), Do::Cast("spark", 0.0, Aim::Foe)),
        (When::After(1.2), Do::Cast("spark", 0.0, Aim::Foe)),
        (When::After(7.0), Do::Cast("gust", 0.0, Aim::Foe)),
        (When::After(1.5), Do::Cast("spark", 0.0, Aim::Foe)),
        (When::After(1.2), Do::Cast("spark", 0.0, Aim::Foe)),
        (When::After(1.2), Do::Cast("spark", 0.0, Aim::Foe)),
        (When::After(1.2), Do::Cast("gust", 0.0, Aim::Foe)),
        (When::After(1.2), Do::Cast("spark", 0.0, Aim::Foe)),
        (When::After(1.2), Do::Cast("spark", 0.0, Aim::Foe)),
        (When::Dead(40.0), Do::Watch),
    ],
    hour: 16.6,
    weather: "partly_cloudy",
    kit: &WHIRL_KIT,
    plain_casts: &["spark"],
    arms: &[],
};

/// The whirl shot's kit: a mage of the air, with a little fire.
const WHIRL_KIT: Kit = Kit {
    train: &[("shaping", 70), ("evocation", 40), ("vitalism", 20)],
    learn: &["wind", "fire", "heal"],
    bar: [
        "cyclone",
        "spark",
        "gust",
        "wind_wall",
        "updraft",
        "wind_leap",
        "windride",
        "mend",
    ],
    lessons: false,
    plain_bar: &[],
    tireless: true,
    level: 40,
};

/// The rider shot (round 29): no foe at all, the wind as a way to go. A wind leap throws the hero
/// up and over the meadow and sets them down on a cushion of air; an updraft is raised ahead and
/// carries them up it, and from its top they ride the wind out over the fields. (The plain film is
/// the game as it was: the same way on foot.)
const RIDER_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [16.0, 0.0, -4.0],
    face: [16.0, 1.0, -30.0],
    secs: 40.0,
    tail: 4.0,
    camera: [5.6, 1.2, -0.24],
    pack: None,
    beats: &[
        (When::At(0.6), Do::Look([16.0, 3.0, -40.0])),
        (
            When::At(1.6),
            Do::Cast("wind_leap", 0.0, Aim::At([16.0, 4.0, -40.0])),
        ),
        (
            When::After(3.4),
            Do::Cast("updraft", 0.0, Aim::At([16.0, 0.0, -36.0])),
        ),
        (When::After(1.4), Do::Run([16.0, -36.0])),
        (When::After(7.0), Do::Look([16.0, 6.0, -110.0])),
        (
            When::After(0.6),
            Do::Cast("windride", 0.0, Aim::At([16.0, 8.0, -110.0])),
        ),
        (When::After(10.0), Do::Look([16.0, 1.0, -130.0])),
    ],
    hour: 16.6,
    weather: "partly_cloudy",
    kit: &RIDER_KIT,
    plain_casts: &[],
    arms: &[],
};

/// The rider shot's kit.
const RIDER_KIT: Kit = Kit {
    train: &[("shaping", 70), ("evocation", 40), ("vitalism", 20)],
    learn: &["wind", "fire", "heal"],
    bar: [
        "wind_leap",
        "updraft",
        "windride",
        "gust",
        "cyclone",
        "wind_wall",
        "spark",
        "mend",
    ],
    lessons: false,
    plain_bar: &[],
    tireless: true,
    level: 40,
};

/// The gale shot (round 29): two hexers on the meadow, who throw steam. A wind wall is stood
/// between, and their bolts are turned aside at it. Then a gust sends their own standing clouds
/// back over them, and the clouds are the hero's from then on. (The plain film is the game as it
/// was: the same two, and fire bolts.)
const GALE_SHOT: Shot = Shot {
    place: Place::Fold,
    start: [16.0, 0.0, -4.0],
    face: [14.0, 1.0, -17.0],
    secs: 40.0,
    tail: 5.0,
    camera: [4.4, 1.4, -0.18],
    pack: None,
    beats: &[
        (When::At(0.4), Do::Mage("hexer", 6, [12.0, 0.0, -24.0])),
        (When::After(0.1), Do::Mage("hexer", 6, [20.0, 0.0, -25.0])),
        (When::At(1.0), Do::Watch),
        (
            When::At(1.6),
            Do::Cast("wind_wall", 0.0, Aim::At([15.0, 0.0, -10.0])),
        ),
        (When::After(9.0), Do::Cast("gust", 0.0, Aim::Caster)),
        (When::After(2.0), Do::Cast("gust", 0.0, Aim::Caster)),
        (When::After(2.0), Do::Cast("spark", 0.0, Aim::Caster)),
        (When::After(1.2), Do::Cast("spark", 0.0, Aim::Caster)),
        (When::After(1.2), Do::Cast("gust", 0.0, Aim::Caster)),
        (When::After(1.5), Do::Cast("spark", 0.0, Aim::Caster)),
        (When::After(1.2), Do::Cast("spark", 0.0, Aim::Caster)),
        (When::Dead(38.0), Do::Watch),
    ],
    hour: 16.6,
    weather: "partly_cloudy",
    kit: &GALE_KIT,
    plain_casts: &["spark"],
    arms: &[],
};

/// The gale shot's kit.
const GALE_KIT: Kit = Kit {
    train: &[("shaping", 70), ("evocation", 40), ("vitalism", 20)],
    learn: &["wind", "fire", "heal"],
    bar: [
        "wind_wall",
        "gust",
        "spark",
        "cyclone",
        "updraft",
        "wind_leap",
        "windride",
        "mend",
    ],
    lessons: false,
    plain_bar: &[],
    tireless: true,
    level: 40,
};

// ---- end of round 29's shots

/// `SPELLS_SCRIPT=<file>`: the shots' staging read from a file instead of this one, so a
/// trial of new beats needs no build. See [`script`] for what the file holds.
fn scripted(shot: Shot) -> Shot {
    let Some(path) = std::env::var_os("SPELLS_SCRIPT") else {
        return shot;
    };
    let read = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
    match read {
        Ok(v) => script(shot, &v),
        Err(e) => {
            tracing::warn!("dark film: script {}: {e}", PathBuf::from(path).display());
            shot
        }
    }
}

/// Kept for the run: a script's words stand where the shots' own constants do.
fn keep(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

fn kept<T>(v: Vec<T>) -> &'static [T] {
    Box::leak(v.into_boxed_slice())
}

fn num(v: &Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32)
}

fn nums<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array()?;
    if a.len() != N {
        return None;
    }
    let mut out = [0.0; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = num(x)?;
    }
    Some(out)
}

fn words(v: &Value) -> Option<&'static [&'static str]> {
    let a = v.as_array()?;
    Some(kept(a.iter().filter_map(Value::as_str).map(keep).collect()))
}

/// A script's aim: "foe", "caster", or a point of the frame.
fn aim_of(v: &Value) -> Option<Aim> {
    match v.as_str() {
        Some("foe") => Some(Aim::Foe),
        Some("caster") => Some(Aim::Caster),
        Some(_) => None,
        None => nums::<3>(v).map(Aim::At),
    }
}

/// A script's when: `"at": s`, `"after": s`, `"near": [m, latest]`, `"piles": [n, latest]`,
/// `"risen": latest`, `"clear": latest`, `"dead": latest`, `"tell": [done, latest]` or
/// `"knows": [spell, latest]`.
fn when_of(b: &Value) -> Option<When> {
    if let Some(s) = b.get("at").and_then(num) {
        return Some(When::At(s));
    }
    if let Some(s) = b.get("after").and_then(num) {
        return Some(When::After(s));
    }
    if let Some([m, latest]) = b.get("near").and_then(nums::<2>) {
        return Some(When::Near(m, latest));
    }
    if let Some([n, latest]) = b.get("piles").and_then(nums::<2>) {
        return Some(When::Piles(n as u32, latest));
    }
    if let Some(s) = b.get("risen").and_then(num) {
        return Some(When::Risen(s));
    }
    if let Some(s) = b.get("clear").and_then(num) {
        return Some(When::Clear(s));
    }
    if let Some(s) = b.get("dead").and_then(num) {
        return Some(When::Dead(s));
    }
    if let Some([done, latest]) = b.get("tell").and_then(nums::<2>) {
        return Some(When::Tell(done, latest));
    }
    let k = b.get("knows")?.as_array()?;
    Some(When::Knows(keep(k.first()?.as_str()?), num(k.get(1)?)?))
}

/// A script's what: `"do"` names it ("cast", "best", "candle", "walk", "run", "look",
/// "watch", "pack", "swing", "charge", "mage", "foe", "bones", "hunt", "fight", "drink"), and beside
/// it stand `spell`, `spells`, `hold`, `aim`, `to`, `count`, `on`, `calling`, `level` and
/// `item` as the beat needs them.
fn what_of(b: &Value) -> Option<Do> {
    let to3 = || b.get("to").and_then(nums::<3>);
    let to2 = || b.get("to").and_then(nums::<2>);
    let word = |k: &str| b.get(k).and_then(Value::as_str).map(keep);
    let count = |k: &str| b.get(k).and_then(Value::as_u64).map(|n| n as u32);
    let aim = || b.get("aim").and_then(aim_of);
    Some(match b.get("do")?.as_str()? {
        "cast" => Do::Cast(
            word("spell")?,
            b.get("hold").and_then(num).unwrap_or(0.0),
            aim()?,
        ),
        "best" => Do::Best(b.get("spells").and_then(words)?, aim()?),
        "candle" => Do::Candle,
        "walk" => Do::Walk(to2()?),
        "run" => Do::Run(to2()?),
        "look" => Do::Look(to3()?),
        "watch" => Do::Watch,
        "pack" => Do::Pack(count("count")?, to3()?),
        "swing" => Do::Swing,
        "charge" => Do::Charge(b.get("on").and_then(Value::as_bool).unwrap_or(true)),
        "mage" => Do::Mage(word("calling")?, count("level")?, to3()?),
        "foe" => Do::Foe(word("calling")?, count("level")?, to3()?),
        "bones" => Do::Bones,
        "hunt" => Do::Hunt,
        "fight" => Do::Fight,
        "drink" => Do::Drink(word("item")?),
        _ => return None,
    })
}

/// A shot restaged by a script: any of `secs`, `tail`, `hour`, `start`, `face`, `camera`,
/// `weather`, `pack` (`[count, [x, y, z]]`), `plain_casts`, `arms`, `kit` (`{train: [[skill,
/// level]], learn, bar, plain_bar, lessons, tireless, level}`) and `beats` (each a [`when_of`] and
/// a [`what_of`] in one object). What the script leaves out stays as the shot has it; a
/// beat that is not understood is said in the log and left out.
fn script(mut shot: Shot, v: &Value) -> Shot {
    let n = |k: &str| v.get(k).and_then(num);
    if let Some(x) = n("secs") {
        shot.secs = x;
    }
    if let Some(x) = n("tail") {
        shot.tail = x;
    }
    if let Some(x) = v.get("hour").and_then(Value::as_f64) {
        shot.hour = x;
    }
    if let Some(x) = v.get("start").and_then(nums::<3>) {
        shot.start = x;
    }
    if let Some(x) = v.get("face").and_then(nums::<3>) {
        shot.face = x;
    }
    if let Some(x) = v.get("camera").and_then(nums::<3>) {
        shot.camera = x;
    }
    if let Some(x) = v.get("weather").and_then(Value::as_str) {
        shot.weather = keep(x);
    }
    if let Some(p) = v.get("pack") {
        shot.pack = p
            .as_array()
            .and_then(|a| Some((a.first()?.as_u64()? as u32, nums::<3>(a.get(1)?)?)));
    }
    if let Some(x) = v.get("plain_casts").and_then(words) {
        shot.plain_casts = x;
    }
    if let Some(x) = v.get("arms").and_then(words) {
        shot.arms = x;
    }
    if let Some(k) = v.get("kit") {
        let mut kit = *shot.kit;
        if let Some(t) = k.get("train").and_then(Value::as_array) {
            kit.train = kept(
                t.iter()
                    .filter_map(|p| {
                        let p = p.as_array()?;
                        Some((keep(p.first()?.as_str()?), p.get(1)?.as_u64()? as u32))
                    })
                    .collect(),
            );
        }
        if let Some(x) = k.get("learn").and_then(words) {
            kit.learn = x;
        }
        if let Some(x) = k.get("bar").and_then(words) {
            let mut bar = [""; 8];
            for (slot, name) in bar.iter_mut().zip(x.iter().copied()) {
                *slot = name;
            }
            kit.bar = bar;
        }
        if let Some(x) = k.get("plain_bar").and_then(words) {
            kit.plain_bar = x;
        }
        if let Some(x) = k.get("lessons").and_then(Value::as_bool) {
            kit.lessons = x;
        }
        if let Some(x) = k.get("tireless").and_then(Value::as_bool) {
            kit.tireless = x;
        }
        if let Some(x) = k.get("level").and_then(Value::as_u64) {
            kit.level = x as u32;
        }
        shot.kit = Box::leak(Box::new(kit));
    }
    if let Some(beats) = v.get("beats").and_then(Value::as_array) {
        let mut out = Vec::new();
        for (i, b) in beats.iter().enumerate() {
            match (when_of(b), what_of(b)) {
                (Some(w), Some(d)) => out.push((w, d)),
                _ => tracing::warn!("dark film: script: beat {i} is not understood: {b}"),
            }
        }
        shot.beats = kept(out);
    }
    shot
}

/// A foe this near the line from the lens to the hero (m, flat) hides the fight, unless it
/// stands within [`BLOCK_NEAR_M`] of the hero, where it is the fight; so does one this near
/// the lens itself.
const BLOCK_WIDE_M: f64 = 0.8;
const BLOCK_NEAR_M: f64 = 0.9;
const BLOCK_LENS_M: f64 = 1.8;
/// How far the view rises over a body in its way: its pitch (radians) and its boom (m), and
/// how fast (1/s).
const LIFT_PITCH: f32 = 0.5;
const LIFT_BOOM: f32 = 1.2;
const LIFT_RATE: f32 = 5.0;
/// The nearest a watched thing counts as for the view's turn past the shoulder, m.
const SHOULDER_NEAR_M: f32 = 3.0;
/// With a foe standing this near (m), the hero does not turn to look at bones.
const BONES_SAFE_M: f64 = 4.0;

/// The night's hour: the moon up, the den's mouth a shade of blue.
const HOUR: f64 = 23.0;
/// How fast the hero walks, as a share of a run.
const WALK_PACE: f32 = 0.36;
/// A run's.
const RUN_PACE: f32 = 0.8;
/// A walk has arrived this near its end, m.
const ARRIVED_M: f64 = 0.35;
/// Frames of play before the first one is kept (bodies built, the den's wolves lying up).
const SETTLE_FRAMES: u32 = 30;
/// Frames drawn and thrown away before each shot's first: the picture's brightness settles
/// over the first second and a half of a new view.
const LEAD_FRAMES: u32 = 18;
/// Frames to wait for bodies before filming anyway.
const MAX_WAIT: u32 = 300;
/// How fast the view turns, a second.
const TURN_RATE: f32 = 3.0;
/// How fast a thrown light flies, m/s (`engine_magic`'s bolt).
const BOLT_SPEED: f32 = 26.0;
/// A charge stops this near its foe and cuts, m (the blade's reach, less a little).
const CUT_REACH_M: f64 = 1.25;
/// A hero scalded by a cloud steps this far past its edge, and not again within
/// `SIDESTEP_GAP_S` (a cast in between stops the step where it is).
const SIDESTEP_PAST_M: f32 = 1.2;
const SIDESTEP_GAP_S: f32 = 0.8;
/// How fast the hero goes at a foe, as a share of a run.
const CHARGE_PACE: f32 = 0.9;
/// The plain film's shots end this long after their last beat, s.
const PLAIN_TAIL: f32 = 1.5;
/// The hero's feet are this far under their middle, m.
const FEET_M: f64 = 0.95;

/// The hero walks to `to` (world, on the ground), and stops there.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Walk {
    pub to: DVec3,
    pub pace: f32,
}

/// A scripted walk into the movement module's intent (`FixedUpdate`, after the player's
/// input, before the step).
pub fn walk(mut q: Query<(Entity, &Walk, &Transform, &mut MoveIntent)>, mut commands: Commands) {
    for (e, w, t, mut intent) in &mut q {
        let to = (w.to - t.translation).as_vec3().with_y(0.0);
        if f64::from(to.length()) <= ARRIVED_M {
            intent.direction = Vec3::ZERO;
            commands.entity(e).remove::<Walk>();
            continue;
        }
        // (Slower over the last step, so it stops on the mark.)
        let pace = w.pace * (to.length() / 0.8).clamp(0.45, 1.0);
        intent.direction = to.normalize() * pace;
        intent.look = None;
    }
}

/// The film's run.
#[derive(Resource, Debug, Clone)]
pub struct DarkFilm {
    pub dir: PathBuf,
    pub fps: u32,
    /// No spells known and a lantern in the hand: the game as it was.
    pub plain: bool,
    /// No pictures (`--spells-blind`): the film is played with the renderer paused and only
    /// film.json written, with a note every frame. A trial of what happens in a minute
    /// instead of half an hour.
    pub blind: bool,
    /// A note every frame, with what moves the hero (`SPELLS_TRACE` set).
    pub trace: bool,
    shots: Vec<Shot>,
    waited: u32,
    prepared: bool,
    settled: u32,
    /// The shot being filmed, and frames of it filmed (`None`: not begun).
    shot: usize,
    frame: Option<u32>,
    lead: u32,
    saved: u32,
    next_beat: usize,
    played_at: f32,
    /// Where the view is turned to (world), or the nearest foe.
    look_at: Option<DVec3>,
    watch: bool,
    /// The hero goes at the nearest foe and cuts at it.
    charge: bool,
    /// The charge is at the foe that casts.
    hunt: bool,
    /// The view is on the nearest pile of bones while one lies.
    bones: bool,
    /// How far the view has risen over a body that stood in its way, 0..1.
    lift: f32,
    /// The most piles of bones that lay at once in this shot, and whether one of them has
    /// gone since (knitted itself, or its necromancer stood it up again).
    piles_most: usize,
    rose: bool,
    /// When the hero last stepped out of a cloud (shot seconds), and to which side.
    stepped_at: f32,
    stepped_left: bool,
    /// Where the hero stood last frame, and which way it faced ([`keep_place`]).
    hero_was: Option<(DVec3, Vec3)>,
    /// The bodies within [`UNDERFOOT_M`] of the hero last frame and where each was, so a
    /// throw can name the one that took the hero along ([`keep_place`]).
    near_were: Vec<(Entity, DVec3)>,
    /// Since when a walk of the hero's has gone nowhere (shot seconds), and whether the log
    /// has said so.
    held_since: Option<(f32, bool)>,
    /// The pack sent for this shot.
    pack: Vec<Entity>,
    log: Vec<Value>,
    hits: Vec<Value>,
    start: Value,
    done: bool,
}

/// `--spells-dark <dir>` on the command line.
pub fn asked() -> Option<PathBuf> {
    film::arg("--spells-dark").map(PathBuf::from)
}

pub fn install(app: &mut App, dir: PathBuf) {
    let _ = std::fs::create_dir_all(dir.join("lead"));
    let fps = film::arg("--spells-fps")
        .and_then(|v| v.parse().ok())
        .unwrap_or(12u32)
        .max(1);
    // (`--spells-shot den,fold`: only those, in that order.)
    let mut shots: Vec<Shot> = film::arg("--spells-shot")
        .unwrap_or_default()
        .split(',')
        .filter_map(|name| match name.trim() {
            "den" => Some(DEN_SHOT),
            "fold" => Some(FOLD_SHOT),
            "barrow" => Some(BARROW_SHOT),
            "blades" => Some(BLADES_SHOT),
            "wakes" => Some(WAKES_SHOT),
            "tempest" => Some(TEMPEST_SHOT),
            "ice" => Some(ICE_SHOT),
            "storm" => Some(STORM_SHOT),
            "snow" => Some(SNOW_SHOT),
            "mist" => Some(MIST_SHOT),
            "learns" => Some(LEARNS_SHOT),
            "shelf" => Some(SHELF_SHOT),
            "company" => Some(COMPANY_SHOT),
            "whirl" => Some(WHIRL_SHOT),
            "rider" => Some(RIDER_SHOT),
            "gale" => Some(GALE_SHOT),
            _ => None,
        })
        .collect();
    if shots.is_empty() {
        shots = vec![DEN_SHOT, FOLD_SHOT, BARROW_SHOT];
    }
    let shots: Vec<Shot> = shots.into_iter().map(scripted).collect();
    // The game as it was has no study: its hero learns nothing from skill or from magic met.
    if std::env::args().any(|a| a == "--spells-plain") {
        app.insert_resource(super::NoStudy);
    }
    // A blind run draws nothing at all: on the VM's software GPU a frame nobody looks at
    // costs three seconds, and a trial of a minute's film took forty. (`SPELLS_DRAW` set
    // draws them anyway, should a trial and its film ever disagree.)
    if std::env::args().any(|a| a == "--spells-blind") && std::env::var_os("SPELLS_DRAW").is_none()
    {
        app.insert_resource(engine::render::RenderPaused);
    }
    app.world
        .resource_mut::<Time>()
        .set_source(TimeSource::Manual {
            step_secs: 1.0 / f64::from(fps),
        });
    app.insert_resource(DarkFilm {
        dir,
        fps,
        plain: std::env::args().any(|a| a == "--spells-plain"),
        blind: std::env::args().any(|a| a == "--spells-blind"),
        trace: std::env::var_os("SPELLS_TRACE").is_some(),
        shots,
        waited: 0,
        prepared: false,
        settled: 0,
        shot: 0,
        frame: None,
        lead: LEAD_FRAMES,
        saved: 0,
        next_beat: 0,
        played_at: 0.0,
        look_at: None,
        watch: false,
        charge: false,
        hunt: false,
        bones: false,
        lift: 0.0,
        piles_most: 0,
        rose: false,
        stepped_at: -10.0,
        stepped_left: false,
        hero_was: None,
        near_were: Vec::new(),
        held_since: None,
        pack: Vec::new(),
        log: Vec::new(),
        hits: Vec::new(),
        start: Value::Null,
        done: false,
    })
    .add_systems(Last, step);
}

/// A point of a place's frame in the world.
fn point(world: &World, place: Place, local: [f32; 3]) -> DVec3 {
    match place {
        Place::Den => {
            let site = cave::CAVES
                .iter()
                .find(|c| c.id == DEN)
                .copied()
                .unwrap_or(cave::CAVES[0]);
            cave::point(world, &site, Vec3::from(local))
        }
        Place::Fold => {
            let site = world
                .get_resource::<stage::Site>()
                .copied()
                .unwrap_or_default();
            let p = site.at(sheepfold::FOLD + Vec3::from(local).with_y(0.0).as_dvec3());
            let ground = world
                .get_resource::<engine::world::Ground>()
                .and_then(|g| g.height(DVec3::new(p.x, p.y + 1000.0, p.z)))
                .unwrap_or(p.y);
            DVec3::new(p.x, ground + f64::from(local[1]), p.z)
        }
        Place::Barrow => barrow::point(
            world,
            [
                f64::from(local[0]),
                f64::from(local[1]),
                f64::from(local[2]),
            ],
        ),
        Place::Lake => {
            let (origin, out, right) = lake_frame(world);
            let p = origin + right * f64::from(local[0]) - out * f64::from(local[2]);
            let ground = world
                .get_resource::<engine::world::Ground>()
                .and_then(|g| g.height(DVec3::new(p.x, 1000.0, p.y)))
                .unwrap_or(LAKE_LEVEL);
            DVec3::new(
                p.x,
                ground.max(lake_level(world)) + f64::from(local[1]),
                p.y,
            )
        }
    }
}

/// The Valley's lake as the tour finds its jetty (`tour::at_jetty`): the water's middle, its
/// level where the water does not say, and the bearing of the jetty's bank from the middle.
const LAKE_MID: DVec2 = DVec2::new(240.0, -175.0);
const LAKE_LEVEL: f64 = 0.0;
/// The lake's water reaches this far from its middle (past the shore everywhere; the ground
/// hides the rest), as the showcase's lake zone has it.
const LAKE_RADIUS_M: f64 = 110.0;
const LAKE_BEARING: f64 = std::f64::consts::PI * 0.9;
/// The lake frame's origin is on the bank this far to the right of the jetty, looking out, m.
const LAKE_SIDE: f64 = 9.0;

/// The lake's surface.
fn lake_level(world: &World) -> f64 {
    world
        .get_resource::<engine::world::Water>()
        .and_then(|w| w.sample(DVec3::new(LAKE_MID.x, LAKE_LEVEL, LAKE_MID.y)))
        .map_or(LAKE_LEVEL, |s| s.surface_height)
}

/// The Valley's lake holds water for the shot. (The game loads the Valley without the lake
/// zone's demo, which is what fills it in the showcase, so its basin is dry sand. Filled here
/// as that demo fills it, once, and only where no water lies yet.)
fn fill_lake(world: &mut World) {
    let mid = DVec3::new(LAKE_MID.x, LAKE_LEVEL, LAKE_MID.y);
    let mut bodies = world.query::<(&engine_water::WaterBody, &Transform)>();
    if bodies
        .iter(world)
        .any(|(_, t)| t.translation.distance(mid) < LAKE_RADIUS_M)
    {
        return;
    }
    world.spawn((
        Name::new("Valley lake"),
        Transform::from_translation(mid),
        engine_water::WaterBody::lake(LAKE_RADIUS_M as f32)
            .with_bed(engine_water::WaterBed::Ground)
            .with_optics(engine_water::WaterOptics::clear_lake()),
    ));
}

/// The lake's frame: its origin on the bank, the way out over the water, and the right hand.
fn lake_frame(world: &World) -> (DVec2, DVec2, DVec2) {
    let bank = DVec2::new(LAKE_BEARING.cos(), LAKE_BEARING.sin());
    let out = -bank;
    let right = DVec2::new(-out.y, out.x);
    let level = lake_level(world);
    let land = world.get_resource::<engine::world::Ground>();
    let ground = |p: DVec2| {
        land.and_then(|g| g.height(DVec3::new(p.x, 1000.0, p.y)))
            .unwrap_or(level)
    };
    let from = LAKE_MID + right * LAKE_SIDE;
    let mut r = 0.0;
    while ground(from + bank * r) < level + 0.3 && r < 110.0 {
        r += 0.5;
    }
    (from + bank * r, out, right)
}

/// How far the water reaches from the lake frame's origin, m, along ways turned this many
/// degrees to the right of straight out (a blind run says them: a crossing is staged along
/// one).
fn lake_ways(world: &World) -> Vec<(i32, f64)> {
    let (origin, out, right) = lake_frame(world);
    let level = lake_level(world);
    let land = world.get_resource::<engine::world::Ground>();
    let ground = |p: DVec2| {
        land.and_then(|g| g.height(DVec3::new(p.x, 1000.0, p.y)))
            .unwrap_or(level)
    };
    (-75..=75)
        .step_by(15)
        .map(|deg| {
            let a = f64::from(deg).to_radians();
            let way = out * a.cos() + right * a.sin();
            // (Past the bank the origin stands on, then to where the ground comes up again.)
            let mut d = 4.0;
            while ground(origin + way * d) < level + 0.3 && d < 260.0 {
                d += 1.0;
            }
            (deg, d)
        })
        .collect()
}

/// A world point in a place's frame (for the log).
fn local(world: &World, place: Place, p: DVec3) -> [f64; 3] {
    let d = p - point(world, place, [0.0; 3]);
    let d = if place == Place::Lake {
        // (Its frame is turned from the world's.)
        let (_, out, right) = lake_frame(world);
        DVec3::new(
            d.x * right.x + d.z * right.y,
            d.y,
            -(d.x * out.x + d.z * out.y),
        )
    } else {
        d
    };
    let r = |v: f64| (v * 10.0).round() / 10.0;
    [r(d.x), r(d.y), r(d.z)]
}

/// The place's foes still standing: (who, where).
fn foes(world: &mut World, place: Place, pack: &[Entity]) -> Vec<(Entity, DVec3)> {
    let all: Vec<Entity> = match place {
        Place::Fold | Place::Lake => pack.to_vec(),
        Place::Den => {
            let mut q = world.query::<(Entity, &CaveFoe)>();
            q.iter(world)
                .filter(|(_, f)| f.cave == DEN)
                .map(|(e, _)| e)
                .collect()
        }
        Place::Barrow => {
            let mut q = world.query_filtered::<Entity, With<BarrowDead>>();
            q.iter(world).collect()
        }
    };
    let mut out: Vec<(Entity, DVec3)> = all
        .into_iter()
        .filter(|&e| {
            world
                .get::<NpcVitals>(e)
                .is_some_and(|v| !v.downed && v.health > 0.0)
        })
        .filter_map(|e| Some((e, world.get::<GlobalTransform>(e)?.translation())))
        // (A body whose place is no number is nobody to look at, walk to or aim at: the
        // view that turned to one took the hero's own place with it.)
        .filter(|(_, p)| p.is_finite() && p.length() < 1.0e6)
        .collect();
    if place == Place::Fold {
        // What a foe's magic raised stands with it (magic's own creatures, not NPC bodies).
        let h = hero(world);
        let mut q = world.query::<(Entity, &GlobalTransform, &Minion, &Vitality)>();
        out.extend(
            q.iter(world)
                .filter(|(_, _, m, v)| m.cast.caster != h && !v.down())
                .map(|(e, g, _, _)| (e, g.translation())),
        );
    }
    out
}

/// The foe that casts, brought for the shot, while it stands.
fn mage(world: &World, pack: &[Entity]) -> Option<(Entity, DVec3)> {
    pack.iter().copied().find_map(|e| {
        world.get::<FoeCaster>(e)?;
        let v = world.get::<NpcVitals>(e)?;
        if v.downed || v.health <= 0.0 {
            return None;
        }
        Some((e, world.get::<GlobalTransform>(e)?.translation()))
    })
}

/// One of the fallen dead has been knit and stands again.
fn risen(world: &mut World) -> bool {
    let mut q = world.query_filtered::<&Knits, With<Minion>>();
    q.iter(world).any(|k| k.left < KNIT_TIMES)
}

/// Keeps count of the bones that lie: a pile gone from the most that lay is one that stands
/// again (its necromancer raises it long before it would knit itself).
fn count_piles(world: &mut World, run: &mut DarkFilm) {
    let mut q = world.query::<&Pile>();
    let lying = q.iter(world).count();
    if lying < run.piles_most {
        run.rose = true;
    }
    run.piles_most = run.piles_most.max(lying);
}

/// The nearest pile of bones that lies.
fn nearest_pile(world: &mut World, from: DVec3) -> Option<DVec3> {
    let mut q = world.query::<(&Pile, &Transform)>();
    q.iter(world)
        .map(|(_, t)| t.translation)
        .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))
}

fn nearest(
    world: &mut World,
    place: Place,
    pack: &[Entity],
    from: DVec3,
) -> Option<(Entity, DVec3, f64)> {
    foes(world, place, pack)
        .into_iter()
        .map(|(e, p)| (e, p, p.distance(from)))
        .min_by(|a, b| a.2.total_cmp(&b.2))
}

/// Sets the night up before the frames that let the world settle.
fn prepare(world: &mut World, run: &mut DarkFilm) {
    let Some(h) = hero(world) else { return };
    // The world's own speed: the reflex slow motion would hold a bite's windup for seconds,
    // and its beats wash the picture for a few frames.
    if let Some(mut p) = world.get_resource_mut::<engine_movement::TimePerception>() {
        p.enabled = false;
        p.cinematic.enabled = false;
    }
    if run.plain && run.shots.iter().any(|s| s.hour >= 20.0 || s.hour < 5.0) {
        // The game as it was by night: a lantern, lit in the dark by the game's own rule.
        film::call(
            world,
            "rpg.give",
            json!({"who": h.to_bits(), "item": "lantern", "count": 1}),
        );
    }
    // The farm's dog comes to stand by whoever is on its meadow, and to the rules it is a
    // predator like the wolves: the hero's chain leaps to it from the mage, eleven metres
    // through the rain. Where no wolves come for it to see off, the dog is elsewhere today.
    let wolves = run
        .shots
        .iter()
        .any(|s| s.pack.is_some() || s.beats.iter().any(|(_, d)| matches!(d, Do::Pack(..))));
    if !wolves {
        let dogs: Vec<Entity> = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .filter(|(_, n)| n.as_str() == "Farm dog")
            .map(|(e, _)| e)
            .collect();
        for e in dogs {
            world.despawn(e);
        }
    }
    if run.blind && run.shots.iter().any(|s| s.place == Place::Lake) {
        tracing::info!(
            "dark film: the lake's far bank, m, by degrees right of straight out: {:?}",
            lake_ways(world)
        );
    }
    cut(world, run);
    run.prepared = true;
}

/// The hero is given a shot's kit, unless this is the plain film of a shot without spells.
fn equip(world: &mut World, run: &DarkFilm, shot: &Shot) {
    let Some(h) = hero(world) else { return };
    if run.plain && shot.plain_casts.is_empty() {
        return;
    }
    for &(skill, to) in shot.kit.train {
        film::call(
            world,
            "rpg.train_free",
            json!({"skills": [skill], "to": to, "who": h.to_bits()}),
        );
    }
    // Deeds until the hero is of the shot's level (a bounded number of them).
    for _ in 0..400 {
        let level = world
            .get::<engine_rpg::Progress>(h)
            .map_or(u32::MAX, |p| p.level);
        if level >= shot.kit.level {
            break;
        }
        film::call(
            world,
            "rpg.grant_xp",
            json!({"who": h.to_bits(), "amount": 500.0, "why": "the film's hero"}),
        );
    }
    super::keep_caster(world);
    if !shot.kit.learn.is_empty() {
        film::call(
            world,
            "magic.learn",
            json!({"caster": h.to_bits(), "effects": shot.kit.learn}),
        );
    }
    let bar: &[&str] = if run.plain && !shot.kit.plain_bar.is_empty() {
        shot.kit.plain_bar
    } else {
        &shot.kit.bar
    };
    film::arrange_bar(world, h, bar);
}

/// The hero is put at the shot's start, and the view behind them.
fn cut(world: &mut World, run: &mut DarkFilm) {
    let Some(h) = hero(world) else { return };
    let Some(shot) = run.shots.get(run.shot).copied() else {
        return;
    };
    if let Some(mut c) = world.get_resource_mut::<engine::world::GameClock>() {
        // (`SPELLS_HOUR=16.5`: a trial of the light, without a build.)
        let hour = std::env::var("SPELLS_HOUR")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(shot.hour);
        c.set_hour(hour);
    }
    if !shot.weather.is_empty() {
        // The sky as the shot wants it, at once, on dry ground, and no working held over
        // from the shot before.
        film::call(world, "magic.sky", json!({"call": "none"}));
        film::call(
            world,
            "weather.set",
            json!({"preset": shot.weather, "transition_s": 0, "auto": false}),
        );
        film::call(world, "weather.ground", json!({"dry": true}));
    }
    // A shot about what the hero learns says it on the screen, as play does.
    if shot.kit.lessons && !run.plain {
        world.insert_resource(Lessons);
    } else {
        world.remove_resource::<Lessons>();
    }
    equip(world, run, &shot);
    // What the shot is fought with, in the plain film too.
    for &item in shot.arms {
        let carried = world
            .get::<engine_rpg::Belongings>(h)
            .is_some_and(|b| b.count(item) > 0);
        if !carried {
            film::call(
                world,
                "rpg.give",
                json!({"who": h.to_bits(), "item": item, "count": 1}),
            );
        }
        film::call(
            world,
            "rpg.equip",
            json!({"who": h.to_bits(), "item": item}),
        );
    }
    // The game as it was lays no ice on water.
    if shot.place == Place::Lake {
        fill_lake(world);
        film::call(world, "magic.ice", json!({"own": !run.plain}));
    }
    // The game as it was draws nothing on a blade.
    if let Some(mut b) = world.get_resource_mut::<super::blades::BladeLooks>() {
        b.off = run.plain && shot.plain_casts.is_empty();
    }
    let feet = point(world, shot.place, shot.start);
    let face = point(world, shot.place, shot.face);
    let dir = (face - feet)
        .as_vec3()
        .with_y(0.0)
        .normalize_or(Vec3::NEG_Z);
    world.entity_mut(h).remove::<(Walk, Scripted)>();
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        *i = MoveIntent::default();
    }
    flow::place_hero(world, h, feet, dir);
    // Rested: a shot is not about the last one's wounds or an empty pool.
    if let Some(mut v) = world.get_mut::<Vitals>(h) {
        v.health = v.max_health;
        v.mana = v.max_mana;
    }
    let yaw = (-dir.x).atan2(-dir.z);
    let mut q = world.query::<&mut PilotCamera>();
    for mut c in q.iter_mut(world) {
        c.distance = shot.camera[0];
        c.shoulder = shot.camera[1];
        c.pitch = shot.camera[2];
        c.yaw = yaw;
    }
    // (A pack sent when the night was set up goes: the shot begins with a fresh one.)
    for e in std::mem::take(&mut run.pack) {
        if let Ok(ec) = world.get_entity_mut(e) {
            ec.despawn();
        }
    }
    if let Some((count, from)) = shot.pack {
        let from = point(world, shot.place, from);
        match sheepfold::send_wolves(world, count, Some(from)) {
            Ok(ids) => run.pack = ids,
            Err(e) => tracing::warn!("dark film: wolves: {e}"),
        }
    }
    run.look_at = Some(face);
    run.watch = false;
    run.charge = false;
    run.hunt = false;
    run.bones = false;
    run.lift = 0.0;
    run.piles_most = 0;
    run.rose = false;
    run.stepped_at = -10.0;
    run.stepped_left = false;
    run.hero_was = None;
    run.near_were.clear();
    run.held_since = None;
    run.next_beat = 0;
    run.played_at = 0.0;
    run.lead = LEAD_FRAMES;
    run.log
        .push(json!({"shot": format!("{:?}", shot.place), "frame": run.saved}));
}

/// The view turns to what the hero looks at, eased, and the body with it unless it walks.
fn track(world: &mut World, run: &mut DarkFilm) {
    let Some(h) = hero(world) else { return };
    let Some(shot) = run.shots.get(run.shot).copied() else {
        return;
    };
    let Some(here) = world.get::<GlobalTransform>(h).map(|t| t.translation()) else {
        return;
    };
    clear_view(world, run, &shot, here);
    let walking = world.get::<Walk>(h).map(|w| w.to);
    let at = if run.watch {
        let foe = nearest(world, shot.place, &run.pack, here);
        // (Nobody turns their back on what still stands in reach to look at bones.)
        let pile = if run.bones && foe.is_none_or(|f| f.2 > BONES_SAFE_M) {
            nearest_pile(world, here)
        } else {
            None
        };
        pile.or(foe.map(|n| n.1)).or(run.look_at)
    } else {
        walking.or(run.look_at)
    };
    let Some(at) = at else { return };
    let to = (at - here).as_vec3().with_y(0.0);
    let dist = to.length();
    if dist < 0.6 {
        return;
    }
    let shoulder = shot.camera[1];
    // The view turns so that what is watched sits in the middle of the picture, past the
    // shoulder. For a foe in reach that would be a quarter turn off it, and a swing goes
    // where the view looks: a film found the hero cutting the air beside a skeleton for ten
    // seconds. So up close the turn is the one for a foe at SHOULDER_NEAR_M.
    let yaw =
        (-to.x).atan2(-to.z) + (shoulder / dist.max(SHOULDER_NEAR_M).max(shoulder + 0.1)).asin();
    let k = 1.0 - (-TURN_RATE / run.fps as f32).exp();
    let mut look = None;
    let mut q = world.query::<&mut PilotCamera>();
    for mut c in q.iter_mut(world) {
        use std::f32::consts::{PI, TAU};
        let turn = (yaw - c.yaw + PI).rem_euclid(TAU) - PI;
        c.yaw += turn * k;
        look = Some(Vec3::new(-c.yaw.sin(), 0.0, -c.yaw.cos()));
    }
    if walking.is_none()
        && world.get::<Scripted>(h).is_none()
        && let Some(look) = look
    {
        // (Whoever watches a foe faces it, not the middle of the picture.)
        let facing = if run.watch { to / dist } else { look };
        flow::face(world, h, facing);
    }
}

/// A body between the lens and the hero hides the fight (a film found a skeleton's skull
/// filling the picture for ten seconds): the view rises over it, and comes down again when
/// the way is clear.
fn clear_view(world: &mut World, run: &mut DarkFilm, shot: &Shot, here: DVec3) {
    let yaw = {
        let mut q = world.query::<&PilotCamera>();
        q.iter(world).next().map(|c| c.yaw)
    };
    let Some(yaw) = yaw else { return };
    let (sin, cos) = (f64::from(yaw.sin()), f64::from(yaw.cos()));
    // Where the lens is from the hero, flat: back along the look and over the shoulder.
    let back = DVec3::new(sin, 0.0, cos);
    let right = DVec3::new(cos, 0.0, -sin);
    let lens = right * f64::from(shot.camera[1]) + back * f64::from(shot.camera[0]);
    let len = lens.length().max(0.1);
    let dir = lens / len;
    let blocked = foes(world, shot.place, &run.pack)
        .into_iter()
        .any(|(_, p)| {
            let d = DVec3::new(p.x - here.x, 0.0, p.z - here.z);
            let along = d.dot(dir);
            let off = (d - dir * along).length();
            (along > BLOCK_NEAR_M && along < len + 0.6 && off < BLOCK_WIDE_M)
                || (d - lens).length() < BLOCK_LENS_M
        });
    let k = 1.0 - (-LIFT_RATE / run.fps as f32).exp();
    run.lift += (f32::from(u8::from(blocked)) - run.lift) * k;
    let mut q = world.query::<&mut PilotCamera>();
    for mut c in q.iter_mut(world) {
        c.pitch = shot.camera[2] - LIFT_PITCH * run.lift;
        c.distance = shot.camera[0] + LIFT_BOOM * run.lift;
    }
}

/// Further than any spell of these shots takes the hero in one frame (a gate, a blink), m.
const THROWN_M: f64 = 40.0;
/// No step of the hero's own is this long: further in one frame is a gate (or a blink), m.
const GATE_STEP_M: f64 = 3.0;
/// How far a walk that went through a gate goes on beyond its far end, m.
const WALK_ON_M: f32 = 3.0;
/// Bodies this near the hero are remembered from frame to frame, m.
const UNDERFOOT_M: f64 = 3.0;

/// Keeps a film from being lost to a throw across the map. Twice in five trials of the
/// company shot the hero stood in the meadow on one frame and on a cart by the yard's gate, a
/// hundred metres off, on the next, both times as limp bodies beside it went non-finite (the
/// crash `engine_magic::hits::said_push` and the animation module's own guard have since
/// ended; no throw has been seen after them). A hero found further off than [`THROWN_M`] is
/// put back where it stood, facing as it faced, before the frame is drawn, and the log names
/// the bodies that stood by it and went the same way. A walk that goes nowhere for half a
/// second says what stands by the hero too.
fn keep_place(world: &mut World, run: &mut DarkFilm, secs: f32) {
    let Some(h) = hero(world) else { return };
    let Some(now) = world
        .get::<Transform>(h)
        .map(|t| (t.translation, t.rotation * Vec3::NEG_Z))
    else {
        return;
    };
    match run.hero_was {
        Some((was, facing)) if now.0.is_finite() && now.0.distance(was) <= THROWN_M => {
            let _ = facing;
            run.hero_was = Some(now);
            // Through a gate in one frame: its walk goes on out of the far end, not back to
            // the near one.
            if now.0.distance(was) > GATE_STEP_M && world.get::<Walk>(h).is_some() {
                // (The way the end it came out of faces: the nearest one's front.)
                let mut q = world.query::<(&engine_magic::space::Gate, &Transform)>();
                let out = q
                    .iter(world)
                    .map(|(_, t)| (t.translation.distance(now.0), t.rotation * Vec3::Z))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map_or(now.1, |(_, n)| n);
                let to = now.0 + (out.with_y(0.0).normalize_or_zero() * WALK_ON_M).as_dvec3();
                if let Some(mut w) = world.get_mut::<Walk>(h) {
                    w.to = to;
                }
                tracing::info!("dark film: {secs:.1} s, through a gate to {:.1?}", now.0);
            }
            use engine::world::physics::{CharacterController, Collider, RigidBody};
            let mut q = world.query_filtered::<(Entity, &GlobalTransform), Or<(
                With<RigidBody>,
                With<CharacterController>,
                With<Collider>,
            )>>();
            run.near_were = q
                .iter(world)
                .map(|(e, g)| (e, g.translation()))
                .filter(|(e, p)| *e != h && p.distance(now.0) < UNDERFOOT_M)
                .collect();
            // By a gate, every frame is told: where the hero is and what the gates are.
            let doors = gates_told(world);
            if doors.iter().any(|(_, at)| at.distance(now.0) < 3.0) {
                let told: Vec<&String> = doors.iter().map(|(s, _)| s).collect();
                tracing::info!(
                    "dark film: {secs:.2} s, by a gate: hero at {:.2?} from {was:.2?}, gates {told:?}",
                    now.0
                );
            }
            // A walk that goes nowhere says what stands by the hero.
            let held = world.get::<Walk>(h).is_some() && now.0.distance(was) < 0.002;
            run.held_since = match (held, run.held_since) {
                (false, _) => None,
                (true, None) => Some((secs, false)),
                (true, Some((since, false))) if secs - since > 0.5 => {
                    let by: Vec<String> = run
                        .near_were
                        .iter()
                        .map(|&(e, at)| {
                            let name = world
                                .get::<Name>(e)
                                .map_or_else(|| format!("{e:?}"), |n| n.as_str().to_string());
                            format!("{name} {:.1}", at.distance(now.0))
                        })
                        .collect();
                    tracing::warn!(
                        "dark film: {secs:.1} s, the hero's walk is held. By it: {by:?}"
                    );
                    Some((since, true))
                }
                (true, kept) => kept,
            };
        }
        Some((was, facing)) => {
            // What took it: the bodies that stood by it and went the same way, and what it
            // now says it stands on.
            let name = |world: &World, e: Entity| {
                world
                    .get::<Name>(e)
                    .map_or_else(|| format!("{e:?}"), |n| n.as_str().to_string())
            };
            let went: Vec<String> = run
                .near_were
                .iter()
                .filter_map(|&(e, at)| {
                    let to = world.get::<GlobalTransform>(e)?.translation();
                    (!to.is_finite() || to.distance(at) > THROWN_M * 0.5)
                        .then(|| format!("{} from {:.1?} to {:.1?}", name(world, e), at, to))
                })
                .collect();
            let stood: Vec<String> = run
                .near_were
                .iter()
                .map(|&(e, at)| format!("{} {:.1}", name(world, e), at.distance(was)))
                .collect();
            let ground = world
                .get::<engine::world::physics::CharacterState>(h)
                .and_then(|s| s.ground_entity)
                .map(|g| name(world, g));
            let deck = world
                .get::<engine_movement::Mover>(h)
                .and_then(|m| m.platform)
                .map(|p| name(world, p.entity));
            let doors: Vec<String> = gates_told(world).into_iter().map(|(s, _)| s).collect();
            tracing::warn!("dark film: {secs:.2} s, at the throw the gates are {doors:?}");
            tracing::warn!(
                "dark film: {secs:.1} s, the hero was thrown from {was:.1?} to {:.1?}; put back. \
                 Ground now {ground:?}, deck {deck:?}. Went with it: {went:?}. By it before: {stood:?}",
                now.0
            );
            flow::place_hero(world, h, was - DVec3::Y * FEET_M, facing);
            if let Some(mut m) = world.get_mut::<engine_movement::Mover>(h) {
                m.platform = None;
                m.velocity = Vec3::ZERO;
            }
            run.log.push(json!({"at": secs, "thrown": true}));
        }
        None => run.hero_was = Some(now),
    }
}

/// A robber with a sword brought for a shot (`"calling": "bandit"`): no magic, the bestiary's
/// own numbers at `level`, an enemy as the game's own robbers are.
fn spawn_fighter(world: &mut World, at: DVec3, face: DVec3, level: u32) -> Result<Entity, String> {
    use engine::core::registry::{call_api, resolve_entity};
    let v = call_api(
        world,
        "npc.spawn",
        json!({"position": [at.x, at.y, at.z], "skills": "soldier", "weapon": "sword",
               "faction": "enemy", "name": "Bandit", "face": [face.x, face.y, face.z]}),
    )
    .map_err(|e| e.to_string())?;
    let e = resolve_entity(world, &v["id"]).map_err(|e| e.to_string())?;
    world.entity_mut(e).insert((
        engine_rpg::Opinion {
            outlook: "bandits".into(),
            faction: "bandit".into(),
            ..Default::default()
        },
        crate::foes::FoeAs("bandit".into()),
    ));
    if world.contains_resource::<engine_rpg::RpgRecords>() {
        let raw = world
            .get::<engine_npc::NpcWeapon>(e)
            .map_or(0.0, |w| w.damage);
        let health = engine_rpg::foes::fit(world, e, "bandit", None, Some(level), raw)?.health;
        if let Some(mut v) = world.get_mut::<NpcVitals>(e) {
            v.max_health = health;
            v.health = health;
        }
        world.entity_mut(e).insert(crate::foes::FoeLooked);
    }
    Ok(e)
}

/// Every portal end as a line for the log, and where it is.
fn gates_told(world: &mut World) -> Vec<(String, DVec3)> {
    let mut q = world.query::<(Entity, &engine_magic::space::Gate, &Transform)>();
    q.iter(world)
        .map(|(e, g, t)| {
            (
                format!(
                    "{e:?} end {} at {:.2?} facing {:.2?} exit {:?} open {} age {:.2} closing {:?}",
                    g.end,
                    t.translation,
                    t.rotation * Vec3::Z,
                    g.exit,
                    g.open(),
                    g.age,
                    g.closing
                ),
                t.translation,
            )
        })
        .collect()
}

/// Out of a cloud that scalds, as anyone would: a few steps to the side (across the line to
/// the nearest foe, turn about), past the cloud's edge. Not in a charge, which has its own
/// way to go, nor in the middle of a cast or of a walk.
fn sidestep(world: &mut World, run: &mut DarkFilm, shot: &Shot, wide: f32, secs: f32) {
    let Some(h) = hero(world) else { return };
    if run.charge
        || secs - run.stepped_at < SIDESTEP_GAP_S
        || world.get::<Casting>(h).is_some()
        || world.get::<Scripted>(h).is_some()
        || world.get::<Walk>(h).is_some()
    {
        return;
    }
    let Some((here, fwd)) = world
        .get::<GlobalTransform>(h)
        .map(|t| (t.translation(), t.rotation() * Vec3::NEG_Z))
    else {
        return;
    };
    let ahead = nearest(world, shot.place, &run.pack, here)
        .map(|(_, p, _)| DVec3::new(p.x - here.x, 0.0, p.z - here.z))
        .filter(|d| d.length() > 0.5)
        .unwrap_or(DVec3::new(f64::from(fwd.x), 0.0, f64::from(fwd.z)))
        .normalize_or(DVec3::NEG_Z);
    run.stepped_left = !run.stepped_left;
    let side = DVec3::new(-ahead.z, 0.0, ahead.x) * if run.stepped_left { -1.0 } else { 1.0 };
    world.entity_mut(h).insert(Walk {
        to: here + side * f64::from(wide + SIDESTEP_PAST_M),
        pace: RUN_PACE,
    });
    run.stepped_at = secs;
    run.log
        .push(json!({"at": secs, "sidestep": (wide * 10.0).round() / 10.0}));
}

/// One cut with the weapon in the hand, unless one is in the air already.
fn swing(world: &mut World, h: Entity) {
    if let Some(mut c) = world.get_mut::<engine_movement::combat::CombatState>(h)
        && c.attack.is_none()
    {
        c.request_attack(engine::world::AttackKind::Melee);
    }
}

/// A charge: the hero goes at the nearest foe still standing, and cuts at it when in reach.
fn fight(world: &mut World, run: &mut DarkFilm, shot: &Shot, secs: f32) {
    let Some(h) = hero(world) else { return };
    if !run.charge || world.get::<Casting>(h).is_some() || world.get::<Scripted>(h).is_some() {
        return;
    }
    let Some(here) = world.get::<GlobalTransform>(h).map(|t| t.translation()) else {
        return;
    };
    let hunted = run
        .hunt
        .then(|| mage(world, &run.pack))
        .flatten()
        .map(|(e, p)| (e, p, 0.0));
    let Some((foe, at, _)) = hunted.or_else(|| nearest(world, shot.place, &run.pack, here)) else {
        world.entity_mut(h).remove::<Walk>();
        return;
    };
    let flat = DVec3::new(at.x - here.x, 0.0, at.z - here.z).length();
    if flat > CUT_REACH_M {
        world.entity_mut(h).insert(Walk {
            to: at,
            pace: CHARGE_PACE,
        });
        return;
    }
    if world.entity_mut(h).take::<Walk>().is_some()
        && let Some(mut i) = world.get_mut::<MoveIntent>(h)
    {
        i.direction = Vec3::ZERO;
    }
    let idle = world
        .get::<engine_movement::combat::CombatState>(h)
        .is_some_and(|c| c.attack.is_none());
    if idle {
        swing(world, h);
        run.log.push(json!({
            "at": secs, "cut": called(world, foe), "m": (flat * 100.0).round() / 100.0,
        }));
    }
}

fn play(world: &mut World, run: &mut DarkFilm, shot: &Shot, what: Do, secs: f32) {
    let Some(h) = hero(world) else { return };
    let here = world
        .get::<GlobalTransform>(h)
        .map_or(DVec3::ZERO, |t| t.translation());
    match what {
        Do::Walk([x, z]) | Do::Run([x, z]) => {
            let to = point(world, shot.place, [x, 0.0, z]);
            world.entity_mut(h).insert(Walk {
                to,
                pace: if matches!(what, Do::Run(..)) {
                    RUN_PACE
                } else {
                    WALK_PACE
                },
            });
            run.watch = false;
            run.log.push(json!({"at": secs, "walk": [x, z]}));
        }
        Do::Look(p) => {
            run.look_at = Some(point(world, shot.place, p));
            run.watch = false;
            run.log.push(json!({"at": secs, "look": p}));
        }
        Do::Watch => {
            run.watch = true;
            run.bones = false;
            run.log.push(json!({"at": secs, "watch": true}));
        }
        Do::Bones => {
            run.watch = true;
            run.bones = true;
            run.log.push(json!({"at": secs, "bones": true}));
        }
        Do::Mage("bandit", level, at) | Do::Foe("bandit", level, at) => {
            // (No caster: a robber with a sword, who comes on and stays to fight.)
            let at = point(world, shot.place, at);
            match spawn_fighter(world, at, here - DVec3::Y * FEET_M, level) {
                Ok(e) => {
                    film::call(
                        world,
                        "npc.order",
                        json!({"ids": [e.to_bits()], "order": {"attack": h.to_bits()}}),
                    );
                    run.pack.push(e);
                }
                Err(e) => tracing::warn!("dark film: bandit: {e}"),
            }
            run.log
                .push(json!({"at": secs, "bandit": true, "level": level}));
        }
        Do::Mage(calling, level, at) | Do::Foe(calling, level, at) => {
            let at = point(world, shot.place, at);
            // The game as it was: every foe that cast was a hexer (unless the shot is about
            // the hero, and keeps its foe).
            let calling = if run.plain && matches!(what, Do::Mage(..)) {
                Vocation::Hexer
            } else {
                Vocation::from_key(calling).unwrap_or(Vocation::Hexer)
            };
            let name = super::foes::calling_defaults(calling).0;
            let feet = here - DVec3::Y * FEET_M;
            match super::foes::spawn_mage(
                world,
                calling,
                at,
                feet,
                Some(level),
                name,
                // (Its own dice for each of a band; the first has the wakes shot's.)
                Some(WAKES_SEED + run.pack.len() as u32),
            ) {
                Ok(e) => {
                    film::call(
                        world,
                        "npc.order",
                        json!({"ids": [e.to_bits()], "order": {"attack": h.to_bits()}}),
                    );
                    run.pack.push(e);
                }
                Err(e) => tracing::warn!("dark film: mage: {e}"),
            }
            run.log
                .push(json!({"at": secs, "mage": calling.key(), "level": level}));
        }
        Do::Swing => {
            swing(world, h);
            run.log.push(json!({"at": secs, "swing": true}));
        }
        Do::Charge(on) => {
            run.charge = on;
            run.watch = on || run.watch;
            run.bones = run.bones && !on;
            if !on {
                world.entity_mut(h).remove::<Walk>();
                if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
                    i.direction = Vec3::ZERO;
                }
            }
            run.log.push(json!({"at": secs, "charge": on}));
        }
        Do::Drink(item) => {
            film::call(
                world,
                "rpg.give",
                json!({"who": h.to_bits(), "item": item, "count": 1}),
            );
            film::call(
                world,
                "rpg.use_item",
                json!({"who": h.to_bits(), "item": item}),
            );
            run.log.push(json!({"at": secs, "drink": item}));
        }
        Do::Hunt => {
            run.charge = true;
            run.hunt = true;
            run.watch = true;
            run.bones = false;
            run.log.push(json!({"at": secs, "hunt": true}));
        }
        Do::Fight => {
            let ids: Vec<u64> = run.pack.iter().map(|e| e.to_bits()).collect();
            film::call(
                world,
                "npc.order",
                json!({"ids": ids, "order": {"attack": h.to_bits()}}),
            );
            run.log.push(json!({"at": secs, "fight": ids.len()}));
        }
        Do::Pack(count, from) => {
            let from = point(world, shot.place, from);
            // (With whoever of an earlier pack still stands.)
            match sheepfold::send_wolves(world, count, Some(from)) {
                Ok(ids) => run.pack.extend(ids),
                Err(e) => tracing::warn!("dark film: wolves: {e}"),
            }
            run.log.push(json!({"at": secs, "pack": count}));
        }
        Do::Best(spells, aim) => {
            let best = spells.iter().copied().find(|&s| {
                super::slot_of(world, h, s).is_some()
                    && !(run.plain && !shot.plain_casts.contains(&s))
            });
            match best {
                Some(spell) => play(world, run, shot, Do::Cast(spell, 0.0, aim), secs),
                None => run.log.push(json!({
                    "at": secs, "best": spells, "error": "none of them on the bar",
                })),
            }
        }
        Do::Candle => {
            let lit = {
                let mut q = world.query::<&SpellLight>();
                q.iter(world).any(|l| {
                    l.kind == engine_magic::light::LightKind::Candle
                        && l.owner == Some(h)
                        && !l.going_out()
                })
            };
            if !lit {
                // (Straight ahead: a light on yourself has no aim.)
                let ahead = run.look_at.unwrap_or(here);
                cast(world, run, shot, "candle", 0.0, None, ahead, secs);
            }
        }
        Do::Cast(spell, hold, aim) => {
            if matches!(aim, Aim::Foe | Aim::Caster) {
                // (The same eyes in the plain film: the view turns to what is fought.)
                run.watch = true;
                run.bones = false;
            }
            let near = |world: &mut World| match nearest(world, shot.place, &run.pack, here) {
                Some((e, p, _)) => (Some(e), p),
                None => (None, run.look_at.unwrap_or(here)),
            };
            let (follow, at) = match aim {
                Aim::At(p) => (None, point(world, shot.place, p)),
                Aim::Foe => near(world),
                Aim::Caster => match mage(world, &run.pack) {
                    Some((e, p)) => (Some(e), p),
                    None => near(world),
                },
            };
            cast(world, run, shot, spell, hold, follow, at, secs);
        }
    }
}

/// One cast of the film: the spell's key on the bar, the crosshair on `at` or on `follow`.
#[allow(clippy::too_many_arguments)]
fn cast(
    world: &mut World,
    run: &mut DarkFilm,
    shot: &Shot,
    spell: &'static str,
    hold: f32,
    follow: Option<Entity>,
    at: DVec3,
    secs: f32,
) {
    let Some(h) = hero(world) else { return };
    if run.plain && !shot.plain_casts.contains(&spell) {
        return;
    }
    let here = world
        .get::<GlobalTransform>(h)
        .map_or(DVec3::ZERO, |t| t.translation());
    let Some(slot) = super::slot_of(world, h, spell) else {
        run.log
            .push(json!({"at": secs, "cast": spell, "error": "not on the bar"}));
        return;
    };
    // A thrown light leads a runner; a light on yourself or a burst is simply there.
    let speed = if spell == "firefly" { BOLT_SPEED } else { 0.0 };
    world.entity_mut(h).remove::<Walk>();
    if let Some(mut i) = world.get_mut::<MoveIntent>(h) {
        i.direction = Vec3::ZERO;
    }
    if shot.kit.tireless {
        // (Both sides of the one pool: the rules' mana, and what magic may spend this step.)
        let full = world.get_mut::<Vitals>(h).map(|mut v| {
            v.mana = v.max_mana;
            v.max_mana
        });
        if let (Some(full), Some(mut c)) = (full, world.get_mut::<MagicCaster>(h)) {
            c.mana = c.mana.max(full);
        }
    }
    film::press_at(world, h, slot, Some(at), follow, hold, speed);
    // (In the log too: a run that dies never writes its film.json.)
    tracing::info!("dark film: {secs:.1} s, cast {spell}");
    let v = world.get::<Vitals>(h).cloned().unwrap_or_default();
    run.log.push(json!({
        "at": secs, "cast": spell, "slot": slot + 1,
        "aim": local(world, shot.place, at),
        "foe": follow.and_then(|e| world.get::<Name>(e)).map(|n| n.as_str().to_string()),
        "foe_m": follow.map(|_| (at.distance(here) * 10.0).round() / 10.0),
        "mana": v.mana.round(), "health": v.health.round(),
    }));
}

/// Twice a second: where everyone is, for film.json.
fn note(world: &mut World, run: &mut DarkFilm, shot: &Shot, secs: f32) {
    let Some(h) = hero(world) else { return };
    let here = world
        .get::<GlobalTransform>(h)
        .map_or(DVec3::ZERO, |t| t.translation());
    let v = world.get::<Vitals>(h).cloned().unwrap_or_default();
    let them: Vec<Value> = foes(world, shot.place, &run.pack)
        .into_iter()
        .map(|(e, p)| {
            json!({
                "name": world.get::<Name>(e).map(|n| n.as_str().to_string()),
                "m": (p.distance(here) * 10.0).round() / 10.0,
                "at": local(world, shot.place, p),
                "health": world
                    .get::<NpcVitals>(e)
                    .map(|v| v.health.round())
                    .or_else(|| world.get::<Vitality>(e).map(|v| v.health.round())),
                "raised": world.get::<Minion>(e).is_some().then_some(true),
                "gathers": world.get::<Casting>(e).map(|c| c.spell.name.clone()),
                "asleep": world.get::<CaveFoe>(e).map(|f| f.sleeping),
            })
        })
        .collect();
    let lights: Vec<Value> = {
        let mut q = world.query::<(&SpellLight, &Transform)>();
        q.iter(world)
            .map(|(l, t)| {
                json!({
                    "kind": format!("{:?}", l.kind),
                    "lm": (l.lm * l.shine).round(),
                    "at": local(world, shot.place, t.translation),
                    "on": matches!(l.place, engine_magic::light::Place::On(..)),
                })
            })
            .collect()
    };
    let traps: Vec<Value> = {
        let mut q = world.query::<(&Trap, &Name)>();
        q.iter(world)
            .filter(|(t, _)| match shot.place {
                Place::Barrow => t.dungeon == barrow::ID,
                Place::Den => t.dungeon == DEN,
                Place::Fold | Place::Lake => false,
            })
            .map(|(t, n)| json!({"name": n.as_str(), "armed": t.armed, "found": t.found}))
            .collect()
    };
    // (What moves the hero, for a blind run or with SPELLS_TRACE set: a film found them
    // thrown down the barrow's hall.)
    let moved = (run.blind || run.trace).then(|| {
        let i = world.get::<MoveIntent>(h).cloned().unwrap_or_default();
        let m = world.get::<engine_movement::Mover>(h);
        json!({
            "dir": i.direction.to_array(), "sprint": i.sprint, "jump": i.jump,
            "dash": i.dash_to.is_some(),
            "mode": m.map(|m| format!("{:?}", m.mode)),
            "vel": m.map(|m| m.velocity.to_array()),
            "grounded": m.map(|m| m.grounded),
            "walk": world.get::<Walk>(h).is_some(),
            "scripted": world.get::<Scripted>(h).is_some(),
            "knock": world.get::<engine::world::Knockback>(h).map(|k| k.velocity.to_array()),
            "push": m.map(|m| m.knockback.to_array()),
            "deck": m.and_then(|m| m.platform).map(|d| {
                json!({"on": called(world, d.entity), "vel": d.velocity.to_array(),
                    "carried": d.carried})
            }),
            "wall": m.and_then(|m| m.wall).and_then(|w| w.entity).map(|e| called(world, e)),
            "ground": world
                .get::<engine::world::physics::CharacterState>(h)
                .and_then(|c| c.ground_entity)
                .map(|e| called(world, e)),
        })
    });
    // The sky, where a shot has one: what magic sees of it, and who is soaked.
    let sky = (!shot.weather.is_empty()).then(|| {
        let s = world
            .get_resource::<engine_magic::Sky>()
            .cloned()
            .unwrap_or_default();
        let mut q = world.query::<&engine_magic::Soaked>();
        json!({
            "storm": (s.storm * 100.0).round() / 100.0,
            "rain_mm_h": s.rain_mm_h.round(),
            "working": s.working.as_ref().map(|w| w.calling.preset()),
            "left_s": s.working.as_ref().map(|w| w.left_s.round()),
            "soaked": q.iter(world).filter(|s| s.soaked()).count(),
        })
    });
    // Bones that lie: how long until each stands again, and whether the thread has it.
    let piles: Vec<Value> = {
        let mut q = world.query::<(&Pile, &Transform)>();
        q.iter(world)
            .map(|(p, t)| {
                json!({
                    "at": local(world, shot.place, t.translation),
                    "stands_in": (p.stands_in() * 10.0).round() / 10.0,
                    "knitting": p.knitting, "knits": p.knits,
                })
            })
            .collect()
    };
    // The ice on the water: how much holds, and whether the hero stands on it.
    let ice = (shot.place == Place::Lake).then(|| {
        let feet = here - DVec3::Y * FEET_M;
        let mut q = world.query::<&engine_magic::ice::Floe>();
        let (mut holds, mut breaking, mut on_ice) = (0, 0, false);
        for f in q.iter(world) {
            if f.holds() {
                holds += 1;
                on_ice |= f.under(feet, 0.0);
            } else {
                breaking += 1;
            }
        }
        let deep = world
            .get_resource::<engine::world::Water>()
            .map(|w| (w.submersion(feet) * 100.0).round() / 100.0);
        json!({"floes": holds, "breaking": breaking, "on_ice": on_ice, "under_water_m": deep})
    });
    // The winds at work, for a blind run: what each holds, and who is in the air.
    let wind = (run.blind || run.trace).then(|| engine_magic::wind::told(world));
    // The marks great spells have on the ground while they gather (round 30): where, how
    // wide, how much of the gathering is over, and whether the cast is gone.
    let tells: Vec<Value> = {
        use engine_magic::tells::{Footprint, TellPart, TellRole};
        let mut q = world.query::<(&TellPart, &Transform)>();
        q.iter(world)
            .filter(|(p, _)| p.role == TellRole::Edge)
            .map(|(p, t)| {
                let (shape, m) = match p.footprint {
                    Footprint::Round { radius } => ("round", radius),
                    Footprint::Line { half } => ("line", half),
                };
                json!({
                    "at": local(world, shot.place, t.translation),
                    "shape": shape, "m": (m * 10.0).round() / 10.0,
                    "done": (p.done * 100.0).round() / 100.0,
                    "going": p.fading.is_some(),
                })
            })
            .collect()
    };
    run.log.push(json!({
        "ice": ice, "wind": wind, "tells": tells,
        "at": secs, "hero": local(world, shot.place, here - DVec3::Y * FEET_M),
        "health": v.health.round(), "mana": v.mana.round(),
        "gathers": world.get::<Casting>(h).map(|c| c.spell.name.clone()),
        "foes": them, "piles": piles, "lights": lights, "traps": traps, "moved": moved,
        "sky": sky,
    }));
}

/// What a body is called, for the trace.
fn called(world: &World, e: Entity) -> String {
    let name = world.get::<Name>(e).map(|n| n.as_str().to_string());
    let kind = if world.get::<BarrowDead>(e).is_some() {
        "barrow dead"
    } else if world.get::<NpcVitals>(e).is_some() {
        "npc"
    } else {
        ""
    };
    format!("{e:?} {} {kind}", name.unwrap_or_default())
}

fn finish(world: &mut World, run: &mut DarkFilm) {
    let end = hero(world).map_or(Value::Null, |h| film::numbers(world, h));
    let out = json!({
        "frames_saved": run.saved, "fps": run.fps, "plain": run.plain,
        "start": run.start, "end": end, "beats": run.log, "hits": run.hits,
        "steps": world.get_resource::<Steps>().map(|s| s.kept.clone()),
    });
    let path = run.dir.join("film.json");
    if let Err(e) = std::fs::write(
        &path,
        serde_json::to_string_pretty(&out).unwrap_or_default(),
    ) {
        tracing::warn!("dark film: {}: {e}", path.display());
    }
    run.done = true;
    world.write_message(AppExit::Success);
}

fn step(
    world: &mut World,
    mut hits: Local<bevy_ecs::message::MessageCursor<SpellHit>>,
    mut harms: Local<bevy_ecs::message::MessageCursor<DamageEvent>>,
) {
    let mut run = world.resource::<DarkFilm>().clone();
    if run.done {
        return;
    }
    let h = hero(world);
    if run.frame.is_none() {
        let ready = *world.resource::<Phase>() == Phase::Play
            && h.is_some_and(|h| world.get::<Vitals>(h).is_some())
            && world.contains_resource::<stage::Site>();
        if ready {
            run.waited += 1;
            if !run.prepared {
                prepare(world, &mut run);
            }
            if crate::tour::hero_built(world) || run.waited > MAX_WAIT {
                run.settled += 1;
            }
            if run.settled >= SETTLE_FRAMES {
                // What the practice said on the screen is cleared away.
                let mut toasts = world.query_filtered::<Entity, With<engine_ui::toast::Toast>>();
                let old: Vec<Entity> = toasts.iter(world).collect();
                for e in old {
                    world.despawn(e);
                }
                // The film's story never fizzles: what is shown is what the spell does.
                if let Some(h) = h
                    && let Some(mut c) = world.get_mut::<MagicCaster>(h)
                {
                    c.steady = true;
                }
                run.start = h.map_or(Value::Null, |h| film::numbers(world, h));
                // (The hero has stood at the start since the night was set up; put there again
                // in case the ground came up under them since.)
                cut(world, &mut run);
                run.frame = Some(0);
            }
        }
        *world.resource_mut::<DarkFilm>() = run;
        return;
    }
    if run.lead > 0 {
        // Drawn and thrown away (a picture is only drawn when one is asked for).
        run.lead -= 1;
        if !run.blind {
            let path = run.dir.join("lead").join(format!("{:05}.png", run.lead));
            world.resource_mut::<Screenshots>().request(path);
        }
        if run.lead == 0 {
            // What arriving said on the screen (autosaved, a dungeon found) is cleared away:
            // the shot's own toasts are the ones to read.
            let mut toasts = world.query_filtered::<Entity, With<engine_ui::toast::Toast>>();
            let old: Vec<Entity> = toasts.iter(world).collect();
            for e in old {
                world.despawn(e);
            }
        }
        track(world, &mut run);
        *world.resource_mut::<DarkFilm>() = run;
        return;
    }
    // A title or a breakthrough earned in a film's fight is not shown over it: its card lies
    // across the middle of the picture for seconds (round 28's high spells film lost its rain
    // of fire to "Army of One").
    crate::titles::quiet(world);
    crate::beyond::quiet(world);
    let n = run.frame.unwrap_or(0);
    let secs = n as f32 / run.fps as f32;
    if n.is_multiple_of(run.fps * 2) && run.shot < run.shots.len() {
        // (Said in the log, so a run that draws no pictures can be followed.)
        tracing::info!("dark film: shot {} at {secs:.0} s", run.shot);
        if run.blind {
            // What each foe brought is about: a blind run says why one stands idle.
            for &e in &run.pack {
                let Some(b) = world.get::<engine_npc::NpcBrain>(e) else {
                    continue;
                };
                let name = world.get::<Name>(e).map_or("?", |n| n.as_str());
                let c = world.get::<engine_npc::NpcCombat>(e);
                let w = world.get::<engine_npc::NpcWeapon>(e);
                tracing::info!(
                    "dark film: {secs:.0} s, {name}: {:?} ({}), alert {:?}, order {:?}, target {:?}, \
                     phase {:?}, weapon range {:?} windup {:?}",
                    b.action,
                    b.destination_reason,
                    b.alert,
                    b.order,
                    b.target,
                    c.map(|c| &c.phase),
                    w.map(|w| w.range),
                    w.map(|w| w.windup),
                );
            }
        }
    }
    let Some(shot) = run.shots.get(run.shot).copied() else {
        // (A blind run waits for no picture: with the renderer paused, one that something
        // else asked for, an autosave's say, would never be drawn.)
        if run.blind || !world.resource::<Screenshots>().has_pending() {
            finish(world, &mut run);
        }
        *world.resource_mut::<DarkFilm>() = run;
        return;
    };
    keep_place(world, &mut run, secs);
    // A blind run says in its log every harm that reaches one of the pack, whoever dealt it
    // (a summoned hound's bite is no hit of the hero's), with the push it says.
    if run.blind
        && let Some(m) = world.get_resource::<bevy_ecs::message::Messages<DamageEvent>>()
    {
        let said: Vec<String> = harms
            .read(m)
            .filter(|d| run.pack.contains(&d.target))
            .map(|d| {
                format!(
                    "{:?} {:.1} on {}, push {:.1}, from {}",
                    d.kind,
                    d.amount,
                    called(world, d.target),
                    d.impulse.length(),
                    d.source.map_or("nobody".into(), |e| called(world, e)),
                )
            })
            .collect();
        for line in said {
            tracing::info!("dark film: {secs:.1} s, harm: {line}");
        }
    }
    // What the hero's spells did.
    let mut scald: Option<f32> = None;
    if let Some(m) = world.get_resource::<bevy_ecs::message::Messages<SpellHit>>() {
        let new: Vec<SpellHit> = hits.read(m).cloned().collect();
        for hit in new {
            let theirs = hit.caster.is_some_and(|c| run.pack.contains(&c));
            // A cloud of theirs on the hero (steam where their frost met their fire, a
            // burning patch): how wide it is.
            if theirs
                && h.is_some()
                && hit.target == h
                && (hit.reaction.is_some() || hit.spell.carrier.duration > 0.5)
            {
                let wide = hit.spell.carrier.radius.clamp(1.5, 4.0);
                scald = Some(scald.map_or(wide, |w: f32| w.max(wide)));
            }
            if (hit.caster != h || h.is_none()) && !theirs {
                continue;
            }
            let name = hit
                .target
                .and_then(|t| world.get::<Name>(t))
                .map(|n| n.as_str().to_string());
            if run.blind {
                tracing::info!(
                    "dark film: {secs:.1} s, {} lands on {name:?} for {:.1}{}",
                    hit.spell.name,
                    hit.damage,
                    if hit.killed { ", which kills" } else { "" }
                );
            }
            run.hits.push(json!({
                "at": secs, "shot": format!("{:?}", shot.place), "spell": hit.spell.name,
                "by": theirs.then(|| hit.caster.map(|c| called(world, c))).flatten(),
                "target": name, "damage": (hit.damage * 10.0).round() / 10.0,
                "killed": hit.killed,
                "point": [(hit.point.x * 10.0).round() / 10.0, (hit.point.z * 10.0).round() / 10.0],
            }));
        }
    }
    if let Some(wide) = scald {
        sidestep(world, &mut run, &shot, wide, secs);
    }
    if run.blind || run.trace || n.is_multiple_of((run.fps / 2).max(1)) {
        note(world, &mut run, &shot, secs);
    }
    // (The plain film has nothing to watch after its last beat: a short tail.)
    let tail = if run.plain && shot.plain_casts.is_empty() {
        shot.tail.min(PLAIN_TAIL)
    } else {
        shot.tail
    };
    let played_out = run.next_beat >= shot.beats.len() && secs >= run.played_at + tail;
    // (`SPELLS_STOP=7.5`: a trial needs only the start of a shot.)
    let stop = std::env::var("SPELLS_STOP")
        .ok()
        .and_then(|v| v.parse::<f32>().ok());
    // A hero who has fallen ends the shot: there is no more of its story to film.
    let fell = h
        .and_then(|h| world.get::<Vitals>(h))
        .is_some_and(|v| v.health <= 0.0);
    if fell {
        run.log.push(json!({"at": secs, "fell": true}));
    }
    if secs >= shot.secs || played_out || fell || stop.is_some_and(|s| secs >= s) {
        run.shot += 1;
        run.frame = Some(0);
        if run.shot < run.shots.len() {
            cut(world, &mut run);
        }
        *world.resource_mut::<DarkFilm>() = run;
        return;
    }
    count_piles(world, &mut run);
    // No beat is asked for while a cast is still in the hands.
    let busy =
        h.is_some_and(|h| world.get::<Casting>(h).is_some() || world.get::<Scripted>(h).is_some());
    let here = h
        .and_then(|h| world.get::<GlobalTransform>(h))
        .map(|t| t.translation());
    while let Some(&(when, what)) = shot.beats.get(run.next_beat) {
        // A fight's last blows have nobody left to land on: they are passed over at once.
        if matches!(what, Do::Best(_, Aim::Foe | Aim::Caster))
            && run.next_beat > 0
            && foes(world, shot.place, &run.pack).is_empty()
        {
            run.next_beat += 1;
            continue;
        }
        if busy && matches!(what, Do::Cast(..) | Do::Best(..) | Do::Candle) {
            break;
        }
        let due = match when {
            When::At(at) => secs >= at,
            When::After(after) => secs >= run.played_at + after,
            When::Near(m, latest) => {
                secs >= latest
                    || here
                        .and_then(|p| nearest(world, shot.place, &run.pack, p))
                        .is_some_and(|f| f.2 <= f64::from(m))
            }
            When::Piles(n, latest) => {
                secs >= latest || {
                    let mut q = world.query::<&Pile>();
                    q.iter(world).count() >= n as usize
                }
            }
            When::Risen(latest) => secs >= latest || run.rose || risen(world),
            When::Clear(latest) => {
                secs >= latest
                    || foes(world, shot.place, &run.pack)
                        .iter()
                        .all(|(e, _)| run.pack.contains(e))
            }
            When::Knows(spell, latest) => {
                secs >= latest || h.is_some_and(|h| super::slot_of(world, h, spell).is_some())
            }
            When::Dead(latest) => {
                secs >= latest
                    || (!run.pack.is_empty() && foes(world, shot.place, &run.pack).is_empty())
            }
            When::Tell(done, latest) => {
                secs >= latest || {
                    use engine_magic::tells::{TellPart, TellRole};
                    let mut q = world.query::<&TellPart>();
                    q.iter(world)
                        .any(|p| p.role == TellRole::Edge && p.fading.is_none() && p.done >= done)
                }
            }
        };
        if !due {
            break;
        }
        play(world, &mut run, &shot, what, secs);
        run.played_at = secs;
        run.next_beat += 1;
        if matches!(what, Do::Cast(..) | Do::Best(..) | Do::Candle) {
            break;
        }
    }
    fight(world, &mut run, &shot, secs);
    track(world, &mut run);
    if !run.blind {
        let path = run.dir.join(format!("{:05}.png", run.saved));
        world.resource_mut::<Screenshots>().request(path);
    }
    run.saved += 1;
    run.frame = Some(n + 1);
    *world.resource_mut::<DarkFilm>() = run;
}

pub fn register(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        walk.after(MovementSet::Intent)
            .before(MovementSet::Act)
            .before(MagicSet::Cast),
    );
    if std::env::var_os("SPELLS_TRACE").is_some() {
        app.init_resource::<Steps>().add_systems(
            FixedUpdate,
            (
                step_in.after(walk).before(MovementSet::Act),
                step_out.after(MovementSet::Act),
            ),
        );
    }
}

/// Every physics step of the hero, for `SPELLS_TRACE`: what went into the step and what came
/// out. The steps around any in which the hero moves fast with no wish to are kept and go
/// into film.json as "steps".
#[derive(Resource, Default)]
struct Steps {
    n: u64,
    into: Option<Value>,
    last: std::collections::VecDeque<Value>,
    hot: u32,
    kept: Vec<Value>,
}

fn step_in(world: &mut World, mut harm: Local<bevy_ecs::message::MessageCursor<DamageEvent>>) {
    let Some(h) = hero(world) else { return };
    let hurt: Vec<String> = world
        .get_resource::<bevy_ecs::message::Messages<DamageEvent>>()
        .map(|m| {
            harm.read(m)
                .filter(|d| d.target == h)
                .map(|d| format!("{d:?}"))
                .collect()
        })
        .unwrap_or_default();
    let m = world.get::<engine_movement::Mover>(h);
    let into = json!({
        "intent": world.get::<MoveIntent>(h).map(|i| format!("{i:?}")),
        "vel": m.map(|m| m.velocity.to_array()),
        "push": m.map(|m| m.knockback.to_array()),
        "pending_dash": m.map(|m| format!("{:?}", m.pending_dash)),
        "deck": m.and_then(|m| m.platform).map(|d| format!("{} {:?}", called(world, d.entity), d)),
        "knock": world.get::<engine::world::Knockback>(h).map(|k| format!("{k:?}")),
        "fight": world.get::<engine_movement::CombatState>(h).map(|c| format!("{c:?}")),
        "hurt": hurt,
        "scripted": world.get::<Scripted>(h).is_some(),
        "walk": world.get::<Walk>(h).is_some(),
    });
    world.resource_mut::<Steps>().into = Some(into);
}

fn step_out(world: &mut World) {
    let Some(h) = hero(world) else { return };
    let Some(m) = world.get::<engine_movement::Mover>(h) else {
        return;
    };
    let wish = world
        .get::<MoveIntent>(h)
        .is_some_and(|i| i.direction.length() > 0.05 || i.dash_to.is_some());
    let fast = m.velocity.length() > 2.0 || m.knockback.length() > 0.5;
    let c = world.get::<engine::world::physics::CharacterState>(h);
    let out = json!({
        "mode": format!("{:?}", m.mode), "vel": m.velocity.to_array(),
        "grounded": m.grounded, "push": m.knockback.to_array(),
        "at": world.get::<Transform>(h).map(|t| t.translation.to_array()),
        "dash": format!("{:?}", m.dash), "leap": format!("{:?}", m.leap),
        "runup": format!("{:?}", m.runup), "mantle": format!("{:?}", m.mantle),
        "vault": format!("{:?}", m.vault), "grapple": format!("{:?}", m.grapple),
        "wall": m.wall.map(|w| format!("{:?} {w:?}", w.entity.map(|e| called(world, e)))),
        "deck": m.platform.map(|d| format!("{} {:?}", called(world, d.entity), d)),
        "ground": c.and_then(|c| c.ground_entity).map(|e| called(world, e)),
        "achieved": c.map(|c| c.velocity.to_array()),
        "wall_normal": c.and_then(|c| c.wall_normal).map(|n| n.to_array()),
        "time": world.get::<engine::core::time::LocalTimeScale>(h).map(|t| format!("{t:?}")),
    });
    let mut s = world.resource_mut::<Steps>();
    s.n += 1;
    let note = json!({"n": s.n, "in": s.into.take(), "out": out});
    if fast && !wish {
        s.hot = 6;
    }
    if s.hot > 0 && s.kept.len() < 80 {
        s.hot -= 1;
        let before: Vec<Value> = s.last.drain(..).collect();
        s.kept.extend(before);
        s.kept.push(note);
    } else {
        if s.last.len() >= 4 {
            s.last.pop_front();
        }
        s.last.push_back(note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_restages_a_shot_and_leaves_the_rest() {
        let v = json!({
            "secs": 12.5,
            "hour": 16.0,
            "pack": [3, [1.0, 0.0, -2.0]],
            "kit": {"train": [["evocation", 30]], "bar": ["spark", "", "jolt"], "lessons": true},
            "beats": [
                {"at": 0.5, "do": "foe", "calling": "stormcaller", "level": 6, "to": [1, 0, -9]},
                {"near": [8.0, 5.0], "do": "cast", "spell": "spark", "aim": "foe"},
                {"knows": ["jolt", 20.0], "do": "best", "spells": ["jolt", "spark"],
                 "aim": "caster"},
                {"after": 1.0, "do": "cast", "spell": "blink", "hold": 0.4, "aim": [2, 0, 3]},
                {"after": 1.0, "do": "walk", "to": [4.0, -5.0]},
                {"after": 1.0, "do": "dance"},
                {"sometime": 1.0, "do": "watch"},
            ],
        });
        let shot = script(LEARNS_SHOT, &v);
        assert_eq!(shot.secs, 12.5);
        assert_eq!(shot.hour, 16.0);
        assert_eq!(shot.pack, Some((3, [1.0, 0.0, -2.0])));
        // What the script does not name stays.
        assert_eq!(shot.tail, LEARNS_SHOT.tail);
        assert_eq!(shot.weather, LEARNS_SHOT.weather);
        assert_eq!(shot.plain_casts, LEARNS_SHOT.plain_casts);
        assert_eq!(shot.kit.train, &[("evocation", 30)]);
        assert_eq!(shot.kit.bar, ["spark", "", "jolt", "", "", "", "", ""]);
        assert!(shot.kit.lessons);
        assert_eq!(shot.kit.tireless, LEARNS_KIT.tireless);
        // The two beats that say nothing known are left out.
        assert_eq!(
            shot.beats,
            &[
                (When::At(0.5), Do::Foe("stormcaller", 6, [1.0, 0.0, -9.0])),
                (When::Near(8.0, 5.0), Do::Cast("spark", 0.0, Aim::Foe)),
                (
                    When::Knows("jolt", 20.0),
                    Do::Best(&["jolt", "spark"], Aim::Caster)
                ),
                (
                    When::After(1.0),
                    Do::Cast("blink", 0.4, Aim::At([2.0, 0.0, 3.0]))
                ),
                (When::After(1.0), Do::Walk([4.0, -5.0])),
            ]
        );
    }

    #[test]
    fn every_shots_spells_are_on_its_bar() {
        // (The learns shot's bar is empty by design: its spells are learnt in it.)
        for shot in [SHELF_SHOT, COMPANY_SHOT] {
            for (_, what) in shot.beats {
                let (spells, plain): (Vec<&str>, bool) = match *what {
                    Do::Cast(s, ..) => (vec![s], false),
                    Do::Best(all, _) => (all.to_vec(), true),
                    _ => continue,
                };
                // The first choice is on the bar, and a second one is the plain film's.
                assert!(shot.kit.bar.contains(&spells[0]), "{}", spells[0]);
                if plain && spells.len() > 1 {
                    let old = spells[spells.len() - 1];
                    assert!(shot.plain_casts.contains(&old), "{old}");
                    assert!(
                        shot.kit.plain_bar.contains(&old) || shot.kit.bar.contains(&old),
                        "{old}"
                    );
                }
            }
        }
    }
}
