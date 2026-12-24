//! Barks: what NPCs shout to each other in a fight, so the player hears a plan coming (one of
//! the fairness floors every tier keeps, engine-design/npc-difficulty.md 4.4; F.E.A.R.'s
//! callouts). Each bark is a [`NoiseEvent`] (enemies near enough hear it, as they hear a
//! callout) and an entry in [`Barks`].
//!
//! Every bark is also said aloud: [`voice_barks`] writes it as an [`engine_world::SpokenLine`]
//! (the words from [`words_of`], a few ways of saying each line; the speaker's name; kind
//! `Shout` for alarms and the crier, else `Bark`), which Audio voices and subtitles and
//! Animation moves the mouth and head from. `line_id` is `bark:<line>:<variant>` (or
//! `bark:<line>:<what>` for lines built from the moment: the hour, the ware, the news), the
//! key of a recorded voice when one exists.

use engine_core::prelude::*;
use engine_world::{LineKind, NoiseEvent, SpokenLine};

use crate::crier::News;
use crate::days::Resident;
use crate::errands::mix;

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
    /// A docker shouting the barge in: "Barge in!"
    BargeIn,
    /// Lifting a load off the barge: "Heave!"
    Heave,
    /// A porter setting goods down at a doorstep: "Here you are, fresh off the barge!"
    Delivered,
    /// A street player calling the crowd: "Roll up, roll up!"
    RollUp,
    /// The puppet show's crowd: "Behind you!"
    BehindYou,
    /// The juggler's crowd: "Ooh!"
    Ooh,
    /// The crowd at the bow: "Bravo!"
    Bravo,
    /// The player bowing and at the hat: "Thank you kindly!"
    ThankYeKindly,
    /// One reaching for their purse at the hat and finding it cut: "My purse! It's gone!"
    PurseGone,
    /// A cutpurse caught: "All right, all right! I'll come quiet!"
    ComeQuiet,
    /// The milk-woman's cry at a corner: "Milk below, maids!"
    MilkBelow,
    /// The pie-man's cry: "Hot pies, hot!"
    HotPies,
    /// One calling a hawker to its door: "Over here!"
    OverHere,
    /// A hawker handing the ware over: "There you are, my dear."
    ThereYouAre,
    /// Calling the children in from the door at dusk: "In you come, now!"
    CallIn,
    /// Under a doorway in a shower: "Where did that come from?"
    Downpour,
    /// Stepping out after it: "That's passed over."
    Clearing,
    /// A shopkeeper at its board to passers-by: "What d'ye lack?"
    WhatDyeLack,
    /// A buyer at a board with nobody at it: "Shop!"
    ShopCall,
    /// A buyer served at a board: "A loaf, please."
    AskFor,
    /// One stopped to watch a craft worked before the door: "Fine work, that."
    FineWork,
    /// The worker answering: "It'll do."
    ItllDo,
    /// A neighbour going by a wall being limewashed: "That brightens the place."
    Brightens,
    /// One going by a supper cooked out of doors: "Something smells good."
    SmellsGood,
    /// The old folk on a bench by day, remembering: "I mind when this was all mud flats."
    OldDays,
    /// One on a bench to one going by: "Out and about, are we?"
    PassingBy,
    /// Round a brazier on a cold day: "Bitter out, isn't it?"
    Bitter,
    /// Sat round a fire of an evening, beginning a yarn: "Did I ever tell you about...".
    Yarn,
    /// A bather jumping in or in the water, to the rest: "Come on in, it's lovely!"
    ComeOnIn,
    /// A beggar sat by the church door, to one going by: "Alms, for pity's sake."
    Alms,
    /// A beggar to one who gave: "Bless you, bless you kindly."
    BlessYou,
    /// A fisher at the landing crying the catch: "Fresh fish! Fresh off the boat!"
    FreshFish,
    /// One on the quay throwing a line to a boat coming in: "Line coming!"
    Line,
    /// Out in the snow: "Snowed in again!"
    SnowDay,
    /// Children round their snowman: "Look at him!"
    Snowman,
    /// A snowball that hit: "Got you!"
    Snowball,
    /// The priest at the church door as the bell rings: "Good morning! Come in, come in."
    ComeIn,
    /// The priest before a hymn: "Let us sing."
    LetUsSing,
    /// The priest before the prayers: "Let us pray."
    LetUsPray,
    /// The priest preaching: "Love thy neighbour, even the one with the noisy goat."
    Sermon,
    /// The priest's blessing at the end of the service: "Go in peace."
    GoInPeace,
    /// Outside the church after the service: "A fine sermon today."
    AfterChurch,
    /// A team shouldering a timber at a frame raising: "On three. Lift!"
    Lift,
    /// The master at a raising, the neighbours come: "Right, let's get her up!"
    LetsRaise,
    /// The frame topped out with its bough: "There she stands!"
    Topped,
    /// Standing about the new frame after: "Good straight timbers, those."
    Timbers,
    /// Outside the door looking up as a storm brews: "Here it comes. Look at that sky."
    StormComing,
    /// Calling the children in before a storm: "Inside, now! All of you!"
    InsideNow,
    /// Looking out after a storm has blown over: "Some blow, that."
    SomeBlow,
    /// Woken from a drugged or spellbound sleep, getting up: "Wha... what happened?"
    Woken,
    /// Hurt and down, calling for help: "Help... someone..."
    HelpMe,
    /// Kneeling by one knocked flat: "Easy now, I've got you."
    EasyNow,
    /// Getting the hurt up: "Up you come. Lean on me."
    LeanOnMe,
    /// At the hurt one's door, letting go: "In you go. Rest now."
    RestNow,
    /// A child struck at, crying out as it runs: "Ow! Ma! Mama!"
    Cry,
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
            BarkLine::ComeIn => "come_in",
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
            BarkLine::BargeIn => "barge_in",
            BarkLine::Heave => "heave",
            BarkLine::Delivered => "delivered",
            BarkLine::RollUp => "roll_up",
            BarkLine::BehindYou => "behind_you",
            BarkLine::Ooh => "ooh",
            BarkLine::Bravo => "bravo",
            BarkLine::ThankYeKindly => "thank_ye_kindly",
            BarkLine::PurseGone => "purse_gone",
            BarkLine::ComeQuiet => "come_quiet",
            BarkLine::MilkBelow => "milk_below",
            BarkLine::HotPies => "hot_pies",
            BarkLine::OverHere => "over_here",
            BarkLine::ThereYouAre => "there_you_are",
            BarkLine::CallIn => "call_in",
            BarkLine::Downpour => "downpour",
            BarkLine::Clearing => "clearing",
            BarkLine::WhatDyeLack => "what_dye_lack",
            BarkLine::ShopCall => "shop_call",
            BarkLine::AskFor => "ask_for",
            BarkLine::FineWork => "fine_work",
            BarkLine::ItllDo => "itll_do",
            BarkLine::Brightens => "brightens",
            BarkLine::SmellsGood => "smells_good",
            BarkLine::OldDays => "old_days",
            BarkLine::PassingBy => "passing_by",
            BarkLine::Bitter => "bitter",
            BarkLine::Yarn => "yarn",
            BarkLine::ComeOnIn => "come_on_in",
            BarkLine::Alms => "alms",
            BarkLine::BlessYou => "bless_you",
            BarkLine::FreshFish => "fresh_fish",
            BarkLine::Line => "line",
            BarkLine::SnowDay => "snow_day",
            BarkLine::Snowman => "snowman",
            BarkLine::Snowball => "snowball",
            BarkLine::Welcome => "welcome",
            BarkLine::LetUsSing => "let_us_sing",
            BarkLine::LetUsPray => "let_us_pray",
            BarkLine::Sermon => "sermon",
            BarkLine::GoInPeace => "go_in_peace",
            BarkLine::AfterChurch => "after_church",
            BarkLine::Lift => "lift",
            BarkLine::LetsRaise => "lets_raise",
            BarkLine::Topped => "topped",
            BarkLine::Timbers => "timbers",
            BarkLine::StormComing => "storm_coming",
            BarkLine::InsideNow => "inside_now",
            BarkLine::SomeBlow => "some_blow",
            BarkLine::Woken => "woken",
            BarkLine::HelpMe => "help_me",
            BarkLine::EasyNow => "easy_now",
            BarkLine::LeanOnMe => "lean_on_me",
            BarkLine::RestNow => "rest_now",
            BarkLine::Cry => "cry",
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

/// Barks waiting to be said aloud at most; past this the oldest are dropped (nothing voices
/// them when [`voice_barks`] doesn't run).
const PENDING_MOST: usize = 64;

/// What a bark says that its line alone doesn't.
#[derive(Debug, Clone, PartialEq)]
pub enum Words {
    /// The watch's hour, 0..24.
    Hour(u32),
    /// A stallholder's ware ("bread").
    Ware(&'static str),
    /// The crier's piece of news.
    News(News),
}

/// Lines this step with what they say beyond the line: (speaker, line, words).
pub(crate) type Detailed = Vec<(Entity, BarkLine, Words)>;

/// The barks of the last few seconds, newest last.
#[derive(Resource, Debug, Default, Clone)]
pub struct Barks {
    pub said: Vec<Bark>,
    /// Said since [`voice_barks`] last ran, to be said aloud.
    pub(crate) pending: Vec<Bark>,
    /// The words of pending barks that need more than their line.
    pub(crate) details: Vec<(Entity, BarkLine, Words)>,
    /// Lines said aloud so far (which way each is said turns on it).
    pub(crate) told: u64,
    /// Asleep (from [`crate::minds::Sleepers`], each step): they say nothing.
    pub(crate) hush: Vec<Entity>,
}

impl Barks {
    /// Say `line` from `speaker` at `at` (feet) for the game to voice and subtitle, with no
    /// noise: a companion's word to its leader shouldn't give them away.
    pub(crate) fn say_quietly(&mut self, now: f64, speaker: Entity, line: BarkLine, at: DVec3) {
        if self.hush.contains(&speaker) {
            return;
        }
        self.said.retain(|b| now - b.time < KEEP);
        self.keep(Bark {
            time: now,
            speaker,
            line,
            at: at + DVec3::Y * 1.6,
        });
    }

    fn keep(&mut self, bark: Bark) {
        self.said.push(bark);
        if self.pending.len() >= PENDING_MOST {
            self.pending.remove(0);
        }
        self.pending.push(bark);
    }

    /// What `speaker`'s `line`, said this step, says beyond its line (the hour, the ware, the
    /// news).
    pub(crate) fn detail(&mut self, speaker: Entity, line: BarkLine, words: Words) {
        if self.details.len() < PENDING_MOST {
            self.details.push((speaker, line, words));
        }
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
        if self.hush.contains(&speaker) {
            return;
        }
        self.said.retain(|b| now - b.time < KEEP);
        let at = at + DVec3::Y * 1.6;
        self.keep(Bark {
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

/// The ways a line is said; `{w}` is the ware, `{W}` the same capitalised.
fn sayings(line: BarkLine) -> &'static [&'static str] {
    use BarkLine::*;
    match line {
        Flush => &[
            "Flush them out!",
            "Drive them out of there!",
            "Get them out of cover!",
        ],
        GoingRound => &["Going round!", "I'll go round!", "Round the side, then!"],
        Volley => &[
            "On my mark... loose!",
            "Draw... and loose!",
            "Together now... loose!",
        ],
        Lob => &["Arrow over!", "Over the top!", "Drop one on them!"],
        FallBack => &["Fall back!", "Back! Get back!", "Pull back, regroup!"],
        Flank => &[
            "Get behind them!",
            "Go round, I'll hold them!",
            "Take them from behind!",
        ],
        WithYou => &["Right behind you.", "With you.", "Lead on."],
        WaitHere => &["I'll wait here.", "I'll be here.", "Right, I'll stay."],
        OnIt => &["On it.", "Leave it to me.", "Consider it done."],
        Parting => &["Fare you well.", "Go well, friend.", "Until we meet again."],
        WatchIt => &["Watch it!", "Mind where you're going!", "Oi! Careful!"],
        GetOut => &[
            "Get out of my house!",
            "Out! Out of my house!",
            "What are you doing in here? Out!",
        ],
        HueAndCry => &[
            "Thief! Stop, thief!",
            "Stop that one! Thief!",
            "Thief! Help, a thief!",
        ],
        FetchGuard => &["Guard! Come quick!", "Watch! Over here!", "Guard! Guard!"],
        Halt => &[
            "Stop right there!",
            "Halt, in the name of the law!",
            "Stand where you are!",
        ],
        Greet => &["Good day.", "Morning to you.", "Fine day.", "Well met."],
        Gossip => &[
            "Did you hear...?",
            "Have you heard the news?",
            "You'll never guess what I heard.",
        ],
        Wary => &[
            "That's the one...",
            "That's them, I'm sure of it.",
            "Keep an eye on that one.",
        ],
        Run => &[
            "Run! Get inside!",
            "Inside, everyone! Quick!",
            "Run! Run for it!",
        ],
        Hour => &["The hour, and all's well!"],
        Challenge => &["Who goes there?", "Halt! Who's that?", "Show yourself!"],
        WhoThere => &["Who's there?", "Hello? Who's there?", "Is someone there?"],
        Murder => &[
            "Murder! Murder! Help, here!",
            "Murder! Somebody help!",
            "Help! Murder!",
        ],
        FoundDead => &[
            "Help! Over here, quick!",
            "Someone help! Over here!",
            "Come quick! Help!",
        ],
        Keen => &["No... no...", "Oh, no... not you...", "Why... why..."],
        StandBack => &[
            "Stand back, all of you!",
            "Back! Give them room!",
            "Everyone back, now!",
        ],
        WhoDidThis => &[
            "Who saw this?",
            "Who did this? Speak up!",
            "Did anyone see what happened?",
        ],
        SawIt => &[
            "It was them! I saw it!",
            "That one! I saw them do it!",
            "I saw it all, it was them!",
        ],
        Hail => &[
            "Well met! An honour!",
            "Good to see you!",
            "Well met, friend!",
        ],
        Welcome => &[
            "Welcome back! For you, the best.",
            "Welcome, welcome! Come in.",
            "Ah, welcome back!",
        ],
        EyeOnYou => &[
            "I've my eye on you.",
            "Watch yourself.",
            "I know your sort.",
        ],
        Huh => &[
            "Hm? What was that?",
            "Huh? Who's there?",
            "What was that noise?",
        ],
        Nothing => &[
            "Must have been the wind.",
            "Nothing. Just the wind.",
            "Hm. Nothing there.",
        ],
        DoIKnowYou => &[
            "Do I know you?",
            "You're new. Which watch?",
            "Haven't seen you before.",
        ],
        NotOneOfUs => &[
            "You're not one of us!",
            "Impostor! You're no watchman!",
            "That's not our coat you're wearing!",
        ],
        SpreadOut => &[
            "Where'd they go? Spread out!",
            "Lost them! Spread out!",
            "Find them! Search everywhere!",
        ],
        NotHere => &["Not here.", "Nobody here.", "Nothing this way."],
        YoureIt => &["You're it!", "Tag! You're it!", "Got you! You're it!"],
        ReadyOrNot => &[
            "Ready or not, here I come!",
            "Ninety-eight, ninety-nine, a hundred! Coming!",
            "Here I come!",
        ],
        FoundYou => &["Found you!", "I see you!", "Got you!"],
        ComeOut => &[
            "Come out, come out, wherever you are!",
            "I give up! Come out!",
            "Where is everyone?",
        ],
        StrikeUp => &["Strike up!", "Play us a tune!", "A dance! Strike up!"],
        Whoop => &["Hey!", "Hoo!", "Hey-ho!"],
        Carol => &[
            "Round and round the green we go!",
            "Hand in hand, and turn about!",
            "Sing hey, the summer's here!",
        ],
        Cheers => &["Your health!", "Good health!", "Down the hatch!"],
        Song => &[
            "Oh, the ale was brown and the night was long!",
            "Come fill the cup and fill it high!",
            "Here's to the miller and his mill!",
        ],
        WhatDidYouSay => &["What did you say?", "Say that again!", "You looking at me?"],
        AndStayDown => &["And stay down!", "Had enough?", "That'll teach you!"],
        TakeItOutside => &[
            "Take it outside!",
            "Not in my house! Outside!",
            "Enough! Out, the pair of you!",
        ],
        AfterYou => &["After you.", "Go on, after you.", "You first."],
        ThankYou => &["Thank you kindly.", "Much obliged.", "Thank you."],
        Ferry => &["Ferry! Ho, ferry!", "Ferry! Over here!", "Ho, ferryman!"],
        Coming => &["Coming!", "Coming across!", "Hold on, coming!"],
        NoWatchman => &[
            "That's no watchman!",
            "He's no watchman! Impostor!",
            "That coat's stolen! Impostor!",
        ],
        Wares => &[
            "Fresh {w}! Come and see!",
            "{W} here! The best in town!",
            "Who'll buy my {w}?",
        ],
        InYouGo => &[
            "In you go.",
            "Head and hands, in you go.",
            "There. Think on what you did.",
        ],
        Jeer => &["Shame on you!", "Thief!", "Shame!", "Serves you right!"],
        Mercy => &["Mercy!", "Have mercy!", "Please, no more!"],
        Drink => &[
            "Here, drink this.",
            "Drink, slowly now.",
            "Some water. Here.",
        ],
        Enough => &[
            "Enough! Leave them be.",
            "That's enough now.",
            "Leave off! They've had enough.",
        ],
        Prayer => &[
            "Earth to earth, ashes to ashes, dust to dust...",
            "Rest eternal grant unto them...",
            "We commit this body to the ground...",
        ],
        Vows => &[
            "Wilt thou have this one to thy wedded spouse?",
            "Wilt thou love, comfort and keep them, in sickness and in health?",
        ],
        IWill => &["I will.", "I will."],
        Blessing => &[
            "Those whom God hath joined together, let no one put asunder.",
            "God bless you both, and keep you.",
        ],
        Hurrah => &["Joy to you both!", "Hurrah!", "Hurrah for the happy pair!"],
        Toast => &[
            "To the happy pair!",
            "To the bride and groom!",
            "Long life and joy to them!",
        ],
        TheWashing => &[
            "The washing!",
            "Rain! Get the washing in!",
            "Oh no, the washing!",
        ],
        Oyez => &["Oyez! Oyez! Oyez!"],
        Proclaim => &["Hear ye, hear ye!"],
        GodSaveTheKing => &["God save the King!"],
        HowMuch => &[
            "How much?",
            "What do you want for that?",
            "How much for this?",
        ],
        Price => &[
            "Three pence, and cheap at that.",
            "Two pence to you.",
            "Four pence. Finest in the market.",
        ],
        TooDear => &[
            "Too dear!",
            "Four pence? Robbery!",
            "That's too much for me.",
        ],
        ForYou => &[
            "For you, friend... two pence.",
            "Go on then, a penny off.",
            "Seeing it's you, two pence.",
        ],
        Done => &["Done!", "Done, then!", "A bargain!"],
        NoThanks => &["No, thank you.", "Not today.", "I'll leave it, thanks."],
        BargeIn => &[
            "Barge in!",
            "Barge alongside! All hands!",
            "Here she comes! Look lively!",
        ],
        Heave => &[
            "Heave!",
            "Mind your backs!",
            "Up she comes!",
            "Easy with that one!",
        ],
        Delivered => &[
            "Here you are, fresh off the barge!",
            "Goods for you!",
            "Where d'you want this?",
            "That's yours, from the warehouse.",
        ],
        RollUp => &[
            "Roll up, roll up! Gather round!",
            "Come one, come all! The show's about to start!",
            "Gather round, good people, gather round!",
        ],
        BehindYou => &[
            "Behind you!",
            "It's behind you!",
            "Look out!",
            "Ha! Take that!",
        ],
        Ooh => &["Ooh!", "How do they do it?", "Higher!", "Don't drop it!"],
        Bravo => &["Bravo!", "Well played!", "More! More!", "Huzzah!"],
        ThankYeKindly => &[
            "Thank you kindly!",
            "Bless you, good people!",
            "A penny for the players!",
            "You're too kind!",
        ],
        PurseGone => &[
            "My purse! It's gone!",
            "I've been robbed!",
            "Where's my purse? It was here!",
            "Cut! My purse strings are cut!",
        ],
        ComeQuiet => &[
            "All right, all right! I'll come quiet!",
            "Get your hands off me!",
            "It weren't me, I swear it!",
            "Mercy! I've mouths to feed!",
        ],
        MilkBelow => &[
            "Milk below, maids! Milk below!",
            "Any milk here? Fresh milk!",
            "Milk, sweet milk! New from the cow!",
        ],
        HotPies => &[
            "Hot pies, hot! Hot pies!",
            "Pies, hot pies! Mutton and eel!",
            "Come buy my hot pies! A penny a pie!",
        ],
        OverHere => &["Over here!", "Here! This door!", "Hold on, I'll have some!"],
        ThereYouAre => &[
            "There you are, my dear.",
            "There you go. Mind, it's hot!",
            "Thank you kindly. Same again tomorrow?",
        ],
        CallIn => &[
            "In you come, now!",
            "Bedtime! Inside, the lot of you!",
            "Don't make me call you twice!",
            "Supper's long done. In, now!",
        ],
        Downpour => &[
            "Where did that come from?",
            "Look at it come down!",
            "It'll pass. It always does.",
            "Soaked through, and I'd only stepped out!",
            "Mind if I share your doorway?",
            "Coming down like stair-rods.",
        ],
        Clearing => &[
            "That's passed over.",
            "Clearing now. Off we go.",
            "There's the sun again.",
            "Well, that laid the dust.",
        ],
        WhatDyeLack => &[
            "What d'ye lack? What d'ye lack?",
            "Fine wares here! Come and see!",
            "What will you buy?",
            "Step up, step up, and look!",
        ],
        ShopCall => &["Shop!", "Hello? Anyone within?", "Shop, there!"],
        FineWork => &[
            "Fine work, that.",
            "How do you get it so even?",
            "My father did that. Never had the knack myself.",
            "You make it look easy.",
        ],
        OldDays => &[
            "I mind when this was all mud flats.",
            "In my day the boats came in so full they sat low as ducks.",
            "Your father was a terror at your age, you know.",
            "Winters were colder then. Proper cold.",
            "There used to be a fine old oak where the well is.",
            "Nobody mends a net like old Hartley did.",
        ],
        SnowDay => &[
            "Snowed in again!",
            "Look at it, a foot deep!",
            "Best get the door clear.",
            "Mind your step, it's thick out here.",
        ],
        Snowman => &[
            "Look at him!",
            "He wants a hat!",
            "Best snowman in the street!",
            "He's taller than you!",
        ],
        ComeIn => &[
            "Good morning! Come in, come in.",
            "Welcome, welcome. Find a seat.",
            "Morning to you. The little ones too!",
            "In you come, out of the wind.",
        ],
        LetUsSing => &["Let us sing.", "Please stand, and let us sing together."],
        LetUsPray => &["Let us pray.", "Let us kneel and pray."],
        Sermon => &[
            "Love thy neighbour, even the one with the noisy goat.",
            "The sea gives, and the sea takes. Be thankful for both.",
            "A kind word costs nothing and is worth a great deal.",
            "Pride, my friends, sinks more boats than storms do.",
            "Mend your nets, and mend your quarrels.",
            "Share your bread, and you will never lack for friends.",
        ],
        GoInPeace => &["Go in peace.", "Go in peace, and keep each other well."],
        Lift => &[
            "On three. Lift!",
            "Together now. Up!",
            "Shoulders under. Lift!",
            "Mind your feet. Up she goes!",
        ],
        LetsRaise => &[
            "Right, let's get her up!",
            "Thank you all for coming. Let's raise a house!",
            "Posts first, then the beam. Look lively!",
        ],
        Topped => &[
            "There she stands!",
            "To the house, and all who live in it!",
            "Up and true. Drink up, all of you!",
        ],
        Timbers => &[
            "Good straight timbers, those.",
            "Not a joint out of true.",
            "My shoulders will feel that tomorrow.",
            "They'll have it roofed before the rains.",
            "Fine work. Who's next for a house, then?",
            "I remember when we raised mine. Wetter day than this.",
        ],
        StormComing => &[
            "Here it comes. Look at that sky.",
            "That's a black one, coming off the water.",
            "Smell that? She'll break within the hour.",
            "Get the shutters to. It's going to blow.",
            "Wind's backed. We're in for it now.",
        ],
        InsideNow => &[
            "Inside, now! All of you!",
            "In you come! Leave it, there's a storm coming!",
            "Home, the lot of you! Quick!",
            "Don't make me call you twice! In!",
        ],
        SomeBlow => &[
            "Some blow, that.",
            "Well, the roof's still on.",
            "That cleared the air.",
            "Worse at sea, I'd wager. Poor souls.",
            "Thought the chimney was coming down.",
        ],
        Woken => &[
            "Wha... what happened?",
            "My head. How long was I out?",
            "Did I... fall asleep?",
            "Ugh. What hit me?",
        ],
        HelpMe => &[
            "Help... someone...",
            "Ohh... my head...",
            "I can't get up... help me...",
            "Somebody... please...",
        ],
        EasyNow => &[
            "Easy now, I've got you.",
            "Can you hear me? Don't try to move yet.",
            "Lie still a moment. You took a fair knock.",
            "Shh, shh. You're all right.",
        ],
        LeanOnMe => &[
            "Up you come. Lean on me.",
            "Arm round my neck. That's it.",
            "Slowly now. I've got you.",
            "On three. One, two...",
        ],
        RestNow => &[
            "In you go. Rest now.",
            "Get yourself to bed. I'll look in later.",
            "You'll be right in a day or two.",
            "Mind the step. Off to bed with you.",
        ],
        Cry => &[
            "Ow! Ma! Mama!",
            "Leave me alone!",
            "Da! Da, help!",
            "Ow! I'm telling!",
        ],
        AfterChurch => &[
            "A fine sermon today.",
            "Did you hear, the miller's girl is to be wed.",
            "He went on a bit, didn't he?",
            "Fine weather for it, at least.",
            "Will we see you at the market?",
            "My knees aren't what they were for all that kneeling.",
        ],
        Snowball => &[
            "Got you!",
            "Ha! Right on the nose!",
            "Take that!",
            "Ha! Too slow!",
        ],
        Line => &[
            "Line coming!",
            "Here, catch!",
            "Heads up! Take the line!",
            "Here she comes, catch hold!",
        ],
        FreshFish => &[
            "Fresh fish! Fresh off the boat!",
            "Herring! Still kicking, these!",
            "Fish, fresh fish! Come and get them!",
            "Caught this morning! Who'll have fish?",
        ],
        ComeOnIn => &[
            "Come on in, it's lovely!",
            "Last one in's a rotten egg!",
            "It's not cold once you're in!",
            "Watch this!",
            "Race you to the post!",
        ],
        Alms => &[
            "Alms, for pity's sake.",
            "A penny for a poor soul?",
            "Spare a coin, good master?",
            "Remember the poor, kind lady.",
            "A crust or a copper, for the love of God.",
        ],
        BlessYou => &[
            "Bless you, bless you kindly.",
            "God keep you, master.",
            "Heaven reward you.",
            "You've a good heart.",
        ],
        Yarn => &[
            "Did I ever tell you about the winter the bay froze?",
            "My grandfather swore he saw it, out past the point.",
            "Now this was before your time...",
            "So there we were, three days out, and not a fish.",
            "You'll not believe what the miller told me.",
        ],
        Bitter => &[
            "Bitter out, isn't it?",
            "I can't feel my fingers.",
            "That wind goes right through you.",
            "Shift up, let a body near the fire.",
            "Frost on the nets again this morning.",
        ],
        PassingBy => &[
            "Out and about, are we?",
            "Good day to you!",
            "Where are you off to in such a hurry?",
            "Mind how you go.",
            "Lovely day for it.",
        ],
        SmellsGood => &[
            "Something smells good.",
            "What's in the pot tonight?",
            "That's set my stomach going.",
            "Save us a bowl, eh?",
        ],
        Brightens => &[
            "That brightens the place.",
            "Doing the front again? Looks fresh.",
            "You've missed a bit. Only joking.",
            "Mine wants doing too, come spring.",
        ],
        ItllDo => &[
            "It'll do.",
            "Years of practice, friend.",
            "Mind your fingers if you come closer.",
            "Ask me again when it's done.",
        ],
        AskFor => &[
            "I'll have one of those, please.",
            "How much for that one?",
            "The usual, if you please.",
            "That one there. Yes, that one.",
        ],
    }
}

/// How a line carries: alarms, the watch's hour, the ferry call and the crier are shouted.
pub fn kind_of(line: BarkLine) -> LineKind {
    use BarkLine::*;
    match line {
        Flush | Volley | FallBack | HueAndCry | FetchGuard | Halt | Run | Hour | Murder
        | FoundDead | StandBack | NotOneOfUs | SpreadOut | Ferry | Coming | NoWatchman
        | TakeItOutside | Oyez | Proclaim | GodSaveTheKing | Wares | BargeIn | RollUp
        | MilkBelow | HotPies | OverHere | CallIn => LineKind::Shout,
        _ => LineKind::Bark,
    }
}

/// The mood a line is said in (a Yarn mood tag; empty is neutral).
pub fn mood_of(line: BarkLine) -> &'static str {
    use BarkLine::*;
    match line {
        Run | Murder | FoundDead | Mercy | TheWashing | ComeQuiet | HelpMe | Cry => "afraid",
        HueAndCry | FetchGuard | Halt | GetOut | WatchIt | NotOneOfUs | NoWatchman
        | WhatDidYouSay | AndStayDown | TakeItOutside | Jeer | EyeOnYou | PurseGone => "angry",
        Keen | Prayer => "sad",
        Hurrah | Toast | Cheers | Whoop | YoureIt | FoundYou | Song | Carol | StrikeUp
        | Welcome | Hail | Done | BehindYou | Ooh | Bravo | ThankYeKindly | ThereYouAre => "happy",
        Oyez | Proclaim | GodSaveTheKing | Hour | Ferry | Wares | RollUp | MilkBelow | HotPies
        | CallIn => "shout",
        _ => "",
    }
}

/// "npc.fenwick_marsh" → "Fenwick Marsh".
pub fn name_from_id(id: &str) -> String {
    let base = id.rsplit('.').next().unwrap_or(id);
    base.split(['_', '-', ' '])
        .filter(|w| !w.is_empty())
        .map(capitalised)
        .collect::<Vec<_>>()
        .join(" ")
}

fn capitalised(w: &str) -> String {
    let mut c = w.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// "Ten o'clock", "Midnight".
fn hour_words(h: u32) -> String {
    const N: [&str; 12] = [
        "Twelve", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
        "Eleven",
    ];
    match h % 24 {
        0 => "Midnight".into(),
        12 => "Noon".into(),
        h => format!("{} o'clock", N[(h % 12) as usize]),
    }
}

/// What the crier cries of `n`; `name` gives a resident's name from an entity or a record id.
fn news_words(n: &News, name: &dyn Fn(Option<Entity>, &str) -> String) -> String {
    let of = name(n.of, "");
    let about = n.about.replace('_', " ");
    let or = |who: &str, other: &str| {
        if who.is_empty() {
            other.to_string()
        } else {
            who.to_string()
        }
    };
    match n.word.as_str() {
        "burial" => format!(
            "Laid to rest this day, {}. God rest their soul!",
            or(&name(None, &n.about), "one of our own")
        ),
        "wedding" => {
            let mut ids = n.about.split_whitespace();
            let a = ids.next().map(|i| name(None, i)).unwrap_or_default();
            let b = ids.next().map(|i| name(None, i)).unwrap_or_default();
            if a.is_empty() || b.is_empty() {
                "A wedding this day! Joy to the happy pair!".into()
            } else {
                format!("Married this day, {a} and {b}! Joy to them both!")
            }
        }
        "stocks" => format!(
            "{} sits in the stocks for {}! Let it be a lesson to all!",
            or(&of, "One"),
            or(&about, "wrongdoing")
        ),
        "theft" => format!(
            "A theft in the town{}! Any who know of it, speak to the watch!",
            if about.is_empty() || about == "theft" {
                String::new()
            } else {
                format!(": {about} taken")
            }
        ),
        "wanted" => format!(
            "Wanted by the watch: {}, for {}! A reward for word of them!",
            or(&of, "a stranger"),
            or(&about, "crimes against the town")
        ),
        "wolves" => "The wolves are driven off the road! Travel safe, good people!".into(),
        "market_tomorrow" => "Market day tomorrow! Bring your goods to the square!".into(),
        "rest_day_tomorrow" => "Tomorrow is the day of rest! Shops shut, and all to church!".into(),
        "all_well" => "All is well in the town! Go about your business!".into(),
        w => format!("Hear the news: {}!", w.replace('_', " ")),
    }
}

/// The words of `line` said the `n`th time (`n` picks among its sayings) and its `line_id`.
pub fn words_of(
    line: BarkLine,
    n: u64,
    words: Option<&Words>,
    name: &dyn Fn(Option<Entity>, &str) -> String,
) -> (String, String) {
    let key = line.name();
    match (line, words) {
        (BarkLine::Hour, Some(Words::Hour(h))) => {
            let text = if (6..20).contains(h) {
                format!("{}, and all's well!", hour_words(*h))
            } else {
                format!("{}, a fine night, and all's well!", hour_words(*h))
            };
            (text, format!("bark:{key}:{h}"))
        }
        (BarkLine::Proclaim, Some(Words::News(news))) => {
            (news_words(news, name), format!("bark:{key}:{}", news.word))
        }
        (_, w) => {
            let all = sayings(line);
            let k = (n % all.len() as u64) as usize;
            let mut text = all[k].to_string();
            let mut id = format!("bark:{key}:{k}");
            let ware = match w {
                Some(Words::Ware(ware)) => Some(*ware),
                _ => None,
            };
            if text.contains("{w}") || text.contains("{W}") {
                let ware = ware.unwrap_or("wares");
                text = text.replace("{w}", ware).replace("{W}", &capitalised(ware));
                id = format!("bark:{key}:{k}:{ware}");
            }
            (text, id)
        }
    }
}

/// Every bark said aloud: a [`SpokenLine`] for each bark since the last step, for Audio to
/// voice and subtitle and Animation to move the mouth from.
pub(crate) fn voice_barks(
    mut barks: ResMut<Barks>,
    who: Query<(Option<&Name>, Option<&Resident>)>,
    residents: Query<(&Resident, Option<&Name>)>,
    mut lines: MessageWriter<SpokenLine>,
) {
    if barks.pending.is_empty() {
        if !barks.details.is_empty() {
            barks.details.clear();
        }
        return;
    }
    let speaker_name = |e: Entity| match who.get(e) {
        Ok((Some(n), _)) => n.as_str().to_string(),
        Ok((None, Some(r))) => name_from_id(&r.id),
        _ => String::new(),
    };
    let name = |e: Option<Entity>, id: &str| -> String {
        if let Some(e) = e {
            return speaker_name(e);
        }
        if id.is_empty() {
            return String::new();
        }
        residents
            .iter()
            .find(|(r, _)| r.id == id)
            .and_then(|(_, n)| n.map(|n| n.as_str().to_string()))
            .unwrap_or_else(|| name_from_id(id))
    };
    let pending = std::mem::take(&mut barks.pending);
    let mut details = std::mem::take(&mut barks.details);
    for b in pending {
        let words = details
            .iter()
            .position(|(s, l, _)| *s == b.speaker && *l == b.line)
            .map(|i| details.swap_remove(i).2);
        let who_id = who
            .get(b.speaker)
            .ok()
            .and_then(|(_, r)| r.map(|r| r.id.as_str()))
            .unwrap_or("");
        let n = mix((who_id, b.line.name(), barks.told));
        barks.told += 1;
        let (text, line_id) = words_of(b.line, n, words.as_ref(), &name);
        lines.write(SpokenLine {
            speaker: Some(b.speaker),
            speaker_name: speaker_name(b.speaker),
            line_id,
            text,
            kind: kind_of(b.line),
            to: None,
            mood: mood_of(b.line).into(),
            secs: 0.0,
            run: 0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_names(_: Option<Entity>, id: &str) -> String {
        name_from_id(id)
    }

    #[test]
    fn every_line_has_words_and_the_moment_fills_them() {
        assert_eq!(name_from_id("npc.fenwick_marsh"), "Fenwick Marsh");
        assert_eq!(name_from_id("ann"), "Ann");
        let (t, id) = words_of(BarkLine::Hour, 0, Some(&Words::Hour(22)), &no_names);
        assert_eq!(t, "Ten o'clock, a fine night, and all's well!");
        assert_eq!(id, "bark:hour:22");
        let (t, id) = words_of(BarkLine::Wares, 1, Some(&Words::Ware("bread")), &no_names);
        assert_eq!(t, "Bread here! The best in town!");
        assert_eq!(id, "bark:wares:1:bread");
        let news = News {
            word: "wedding".into(),
            about: "npc.ann_cole npc.tom_reeve".into(),
            of: None,
            at_h: 0.0,
            told: 0,
        };
        let (t, _) = words_of(BarkLine::Proclaim, 0, Some(&Words::News(news)), &no_names);
        assert_eq!(
            t,
            "Married this day, Ann Cole and Tom Reeve! Joy to them both!"
        );
        assert_eq!(kind_of(BarkLine::Oyez), LineKind::Shout);
        assert_eq!(kind_of(BarkLine::Greet), LineKind::Bark);
    }
}
