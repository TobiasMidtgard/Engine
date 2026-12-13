//! Barks: what NPCs shout to each other in a fight, so the player hears a plan coming (one of
//! the fairness floors every tier keeps, engine-design/npc-difficulty.md 4.4; F.E.A.R.'s
//! callouts). Each bark is a [`NoiseEvent`] (enemies near enough hear it, as they hear a
//! callout) and an entry in [`Barks`], which game code reads for voice lines and subtitles.

use engine_core::prelude::*;
use engine_world::NoiseEvent;

/// Barks kept in [`Barks::said`] this long (s).
const KEEP: f64 = 10.0;
/// How far a bark carries (m).
pub const BARK_RADIUS: f32 = 30.0;

/// What was shouted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BarkLine {
    /// "Flush them out!": an archer calls a mate round the foe's cover.
    Flush,
    /// "Going round!": the mate sent round answers.
    GoingRound,
    /// "On my mark... loose!": the archers loose together.
    Volley,
    /// "Arrow over!": an arrow lobbed over cover.
    Lob,
    /// "Fall back!": a push that failed pulls back to try again.
    FallBack,
    /// "Get behind them!": one of a pair of fighters sends the other round behind its foe.
    Flank,
    /// A companion told to follow again: "Right behind you."
    WithYou,
    /// A companion told to wait: "I'll wait here."
    WaitHere,
    /// A companion sent at someone: "On it."
    OnIt,
    /// A companion dismissed, or leaving: "Fare you well."
    Parting,
    /// Someone in a crowd shoved aside by a runner: "Watch it!"
    WatchIt,
    /// An owner to someone in their house: "Get out of my house!"
    GetOut,
    /// A witness raising the hue and cry: "Thief! Stop, thief!"
    HueAndCry,
    /// A witness at a guard: "Guard! Come quick!"
    FetchGuard,
    /// A guard to the culprit: "Stop right there!"
    Halt,
    /// A villager passing you: "Good day."
    Greet,
    /// Passing on news in a talk: "Did you hear...?"
    Gossip,
    /// Seeing someone it has heard of: "That's the one..." (muttered).
    Wary,
    /// Fleeing danger, to those about: "Run! Get inside!"
    Run,
    /// The watch on its round, on the hour: "Ten o'clock, and all's well!"
    Hour,
    /// The watch to someone abroad after dark: "Who goes there?"
    Challenge,
    /// Woken by a noise, at the door with a light: "Who's there?"
    WhoThere,
    /// Finding someone killed: "Murder! Murder! Help, here!"
    Murder,
    /// Finding someone dead: "Help! Over here, quick!"
    FoundDead,
    /// The household of the dead, kneeling by them: "No... no..."
    Keen,
    /// The watch at a body, to the crowd: "Stand back, all of you!"
    StandBack,
    /// The watch, having viewed the body: "Who saw this?"
    WhoDidThis,
    /// A witness to the watch: "It was them! I saw it!"
    SawIt,
    /// One who honours you, coming up: "Well met! An honour!"
    Hail,
    /// A keeper to one it honours: "Welcome back! For you, the best."
    Welcome,
    /// The watch to one it thinks ill of: "I've my eye on you."
    EyeOnYou,
    /// Half seeing or hearing something: "Hm? What was that?"
    Huh,
    /// Gone to look and found nothing: "Must have been the wind."
    Nothing,
    /// One of the watch to a face it doesn't know in its coat: "Do I know you?"
    DoIKnowYou,
    /// Seen through: "You're not one of us!"
    NotOneOfUs,
    /// The hue lost sight of them: "Where'd they go? Spread out!"
    SpreadOut,
    /// Looked and found no one: "Not here."
    NotHere,
    /// A child at tag, touching another: "You're it!"
    YoureIt,
    /// Done counting at hide and seek: "Ready or not, here I come!"
    ReadyOrNot,
    /// Seeking, seeing a hider: "Found you!"
    FoundYou,
    /// Seeking, given up: "Come out, come out, wherever you are!"
    ComeOut,
    /// The piper, as the dance begins: "Strike up!"
    StrikeUp,
    /// A dancer going in to the middle: "Hey!"
    Whoop,
    /// The leader of a ring with no piper, singing the verse for the ring to answer.
    Carol,
    /// A toast at the inn: "Your health!"
    Cheers,
    /// Leading the inn in a song.
    Song,
    /// A drunk picking a fight: "What did you say?"
    WhatDidYouSay,
    /// The one who won a brawl: "And stay down!"
    AndStayDown,
    /// The innkeeper parting a brawl: "Take it outside!"
    TakeItOutside,
    /// Standing aside at a narrow way for someone coming over: "After you."
    AfterYou,
    /// Passing someone who stood aside: "Thank you kindly."
    ThankYou,
    /// Calling the ferry over from the far bank: "Ferry! Ho, ferry!"
    Ferry,
    /// The ferryman answering a call: "Coming!"
    Coming,
    /// A witness crying an impostor in the watch's colours: "That's no watchman!"
    NoWatchman,
    /// A stallholder crying its wares: "Fresh bread!" (the story event "cry" names the ware).
    Wares,
    /// A guard locking a culprit in the stocks: "In you go."
    InYouGo,
    /// One of the crowd at the stocks: "Shame on you!", "Thief!".
    Jeer,
    /// The one in the stocks, hit: "Mercy!".
    Mercy,
    /// Kin bringing water to the stocks: "Here, drink this."
    Drink,
    /// An elder or a priest at the stocks: "Enough! Leave them be."
    Enough,
    /// The priest at a grave: "Earth to earth, ashes to ashes...".
    Prayer,
    /// The priest at the church door asking one of a couple: "Wilt thou have this one...?".
    Vows,
    /// The answer: "I will."
    IWill,
    /// The priest blessing a couple: "Those whom God hath joined...".
    Blessing,
    /// A cheer for a wedded couple: "Joy to you both!", "Hurrah!".
    Hurrah,
    /// Drinking a wedded couple's health: "To the happy pair!".
    Toast,
    /// Rain on wash day, running out to the line: "The washing!".
    TheWashing,
    /// The town crier, after the bell: "Oyez! Oyez! Oyez!".
    Oyez,
    /// The town crier reading a piece of news (the `proclaim` story event says which).
    Proclaim,
    /// The town crier's close: "God save the King!".
    GodSaveTheKing,
    /// A shopper at a counter: "How much?"
    HowMuch,
    /// The stallholder's price.
    Price,
    /// The shopper haggling: "Too dear!"
    TooDear,
    /// The stallholder coming down: "For you, friend..."
    ForYou,
    /// A sale struck: "Done!"
    Done,
    /// A shopper walking off: "No, thank you."
    NoThanks,
}

impl BarkLine {
    pub fn name(self) -> &'static str {
        match self {
            BarkLine::Flush => "flush",
            BarkLine::GoingRound => "going_round",
            BarkLine::Volley => "volley",
            BarkLine::Lob => "lob",
            BarkLine::FallBack => "fall_back",
            BarkLine::Flank => "flank",
            BarkLine::WithYou => "with_you",
            BarkLine::WaitHere => "wait_here",
            BarkLine::OnIt => "on_it",
            BarkLine::Parting => "parting",
            BarkLine::WatchIt => "watch_it",
            BarkLine::GetOut => "get_out",
            BarkLine::HueAndCry => "hue_and_cry",
            BarkLine::FetchGuard => "fetch_guard",
            BarkLine::Halt => "halt",
            BarkLine::Greet => "greet",
            BarkLine::Gossip => "gossip",
            BarkLine::Wary => "wary",
            BarkLine::Run => "run",
            BarkLine::Hour => "hour",
            BarkLine::Challenge => "challenge",
            BarkLine::WhoThere => "who_there",
            BarkLine::Murder => "murder",
            BarkLine::FoundDead => "found_dead",
            BarkLine::Keen => "keen",
            BarkLine::StandBack => "stand_back",
            BarkLine::WhoDidThis => "who_did_this",
            BarkLine::SawIt => "saw_it",
            BarkLine::Hail => "hail",
            BarkLine::Welcome => "welcome",
            BarkLine::EyeOnYou => "eye_on_you",
            BarkLine::Huh => "huh",
            BarkLine::Nothing => "nothing",
            BarkLine::DoIKnowYou => "do_i_know_you",
            BarkLine::NotOneOfUs => "not_one_of_us",
            BarkLine::SpreadOut => "spread_out",
            BarkLine::NotHere => "not_here",
            BarkLine::YoureIt => "youre_it",
            BarkLine::ReadyOrNot => "ready_or_not",
            BarkLine::FoundYou => "found_you",
            BarkLine::ComeOut => "come_out",
            BarkLine::StrikeUp => "strike_up",
            BarkLine::Whoop => "whoop",
            BarkLine::Carol => "carol",
            BarkLine::Cheers => "cheers",
            BarkLine::Song => "song",
            BarkLine::WhatDidYouSay => "what_did_you_say",
            BarkLine::AndStayDown => "and_stay_down",
            BarkLine::TakeItOutside => "take_it_outside",
            BarkLine::AfterYou => "after_you",
            BarkLine::ThankYou => "thank_you",
            BarkLine::Ferry => "ferry",
            BarkLine::Coming => "coming",
            BarkLine::NoWatchman => "thats_no_watchman",
            BarkLine::Wares => "wares",
            BarkLine::InYouGo => "in_you_go",
            BarkLine::Jeer => "jeer",
            BarkLine::Mercy => "mercy",
            BarkLine::Drink => "drink",
            BarkLine::Enough => "enough",
            BarkLine::Prayer => "prayer",
            BarkLine::Vows => "vows",
            BarkLine::IWill => "i_will",
            BarkLine::Blessing => "blessing",
            BarkLine::Hurrah => "hurrah",
            BarkLine::Toast => "toast",
            BarkLine::TheWashing => "the_washing",
            BarkLine::Oyez => "oyez",
            BarkLine::Proclaim => "proclaim",
            BarkLine::GodSaveTheKing => "god_save_the_king",
            BarkLine::HowMuch => "how_much",
            BarkLine::Price => "price",
            BarkLine::TooDear => "too_dear",
            BarkLine::ForYou => "for_you",
            BarkLine::Done => "done",
            BarkLine::NoThanks => "no_thanks",
        }
    }
}

/// One bark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bark {
    /// World clock (s).
    pub time: f64,
    pub speaker: Entity,
    pub line: BarkLine,
    /// Where it was shouted from (head height).
    pub at: DVec3,
}

/// The barks of the last few seconds, newest last.
#[derive(Resource, Debug, Default, Clone)]
pub struct Barks {
    pub said: Vec<Bark>,
}

impl Barks {
    /// Say `line` from `speaker` at `at` (feet) for the game to voice and subtitle, with no
    /// noise: a companion's word to its leader shouldn't give them away.
    pub(crate) fn say_quietly(&mut self, now: f64, speaker: Entity, line: BarkLine, at: DVec3) {
        self.said.retain(|b| now - b.time < KEEP);
        self.said.push(Bark {
            time: now,
            speaker,
            line,
            at: at + DVec3::Y * 1.6,
        });
    }

    /// Shout `line` from `speaker` at `at` (feet): kept here, and a noise for whoever is near.
    pub(crate) fn say(
        &mut self,
        now: f64,
        speaker: Entity,
        line: BarkLine,
        at: DVec3,
        noise: &mut MessageWriter<NoiseEvent>,
    ) {
        self.said.retain(|b| now - b.time < KEEP);
        let at = at + DVec3::Y * 1.6;
        self.said.push(Bark {
            time: now,
            speaker,
            line,
            at,
        });
        noise.write(NoiseEvent {
            position: at,
            radius: BARK_RADIUS,
            source: Some(speaker),
        });
    }

    /// The barks `speaker` gave since `since` (world clock).
    pub fn by(&self, speaker: Entity, since: f64) -> impl Iterator<Item = &Bark> {
        self.said
            .iter()
            .filter(move |b| b.speaker == speaker && b.time >= since)
    }
}
