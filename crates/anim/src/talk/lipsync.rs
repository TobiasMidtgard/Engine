//! Lip sync from text: a line's words become a timed track of mouth shapes (visemes), and the
//! mouth at any moment is the track's shapes blended by how much each one dominates there
//! (Cohen and Massaro's coarticulation: a closed "m" or a rounded "oo" pulls its neighbours
//! toward it, a "t" or "k" hardly shows). Until voices exist the timing comes from the text:
//! about 13 phonemes a second in connected speech, longer on stressed words and at the ends of
//! phrases, with pauses at commas and full stops.
//!
//! Spelling becomes sounds by a small set of English rules (digraphs first: "th", "sh", "ch",
//! "ph", "oo", "ee", "igh", a silent final "e" that lengthens the vowel before it). It is
//! wrong on many words, but a wrong vowel shows as a slightly different open mouth; what the
//! eye catches is lips that close on "m", "b" and "p", lips that round on "oo" and "w", teeth
//! on the lip for "f" and "v", and a jaw that moves with the syllables, and these the rules get
//! right.

/// A mouth shape class (Meta's fifteen visemes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Viseme {
    /// Silence: lips together, relaxed.
    Sil,
    /// p, b, m: lips pressed shut.
    PP,
    /// f, v: lower lip under the upper teeth.
    FF,
    /// th: tongue between the teeth.
    TH,
    /// t, d: tongue behind the teeth, jaw a little open.
    DD,
    /// k, g, ng: back of the tongue up.
    KK,
    /// ch, j, sh, zh: lips pushed out.
    CH,
    /// s, z: teeth together, lips spread.
    SS,
    /// n, l.
    NN,
    /// r.
    RR,
    /// a as in "car".
    AA,
    /// e as in "bed".
    E,
    /// i as in "see".
    I,
    /// o as in "go".
    O,
    /// u as in "too", and w.
    U,
}

/// A mouth: the shapes a face can make, each 0..1 (ARKit's names in brackets).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Mouth {
    /// Jaw open (jawOpen).
    pub jaw: f32,
    /// Lips pressed together (mouthPress, mouthClose).
    pub press: f32,
    /// Lips pushed out and rounded, a small opening (mouthPucker).
    pub pucker: f32,
    /// Lips rounded open like a funnel (mouthFunnel).
    pub funnel: f32,
    /// Corners pulled wide (mouthStretch).
    pub stretch: f32,
    /// Upper lip raised off the teeth (mouthUpperUp).
    pub upper_up: f32,
    /// Lower lip pulled down off the teeth (mouthLowerDown).
    pub lower_down: f32,
    /// Lower lip rolled in under the teeth (mouthRollLower).
    pub roll_lower: f32,
    /// Corners drawn up and back, as in "ee" (mouthSmile).
    pub smile: f32,
}

impl Mouth {
    fn scaled(self, k: f32) -> Self {
        Self {
            jaw: self.jaw * k,
            press: self.press * k,
            pucker: self.pucker * k,
            funnel: self.funnel * k,
            stretch: self.stretch * k,
            upper_up: self.upper_up * k,
            lower_down: self.lower_down * k,
            roll_lower: self.roll_lower * k,
            smile: self.smile * k,
        }
    }

    fn add(self, o: Self) -> Self {
        Self {
            jaw: self.jaw + o.jaw,
            press: self.press + o.press,
            pucker: self.pucker + o.pucker,
            funnel: self.funnel + o.funnel,
            stretch: self.stretch + o.stretch,
            upper_up: self.upper_up + o.upper_up,
            lower_down: self.lower_down + o.lower_down,
            roll_lower: self.roll_lower + o.roll_lower,
            smile: self.smile + o.smile,
        }
    }
}

impl Viseme {
    /// The mouth this viseme makes at full strength.
    pub fn mouth(self) -> Mouth {
        let m =
            |jaw, press, pucker, funnel, stretch, upper_up, lower_down, roll_lower, smile| Mouth {
                jaw,
                press,
                pucker,
                funnel,
                stretch,
                upper_up,
                lower_down,
                roll_lower,
                smile,
            };
        // Hand-tuned from Meta's viseme reference and JALI's rules (lips that must close or
        // touch the teeth do, tongue sounds leave the lips to their neighbours).
        match self {
            Viseme::Sil => m(0.02, 0.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
            Viseme::PP => m(0.0, 0.9, 0.1, 0.0, 0.0, 0.0, 0.0, 0.15, 0.0),
            Viseme::FF => m(0.1, 0.1, 0.0, 0.0, 0.05, 0.25, 0.0, 0.6, 0.0),
            Viseme::TH => m(0.26, 0.0, 0.0, 0.0, 0.1, 0.05, 0.15, 0.0, 0.0),
            Viseme::DD => m(0.26, 0.0, 0.0, 0.0, 0.15, 0.05, 0.15, 0.0, 0.1),
            Viseme::KK => m(0.32, 0.0, 0.0, 0.0, 0.2, 0.0, 0.1, 0.0, 0.0),
            Viseme::CH => m(0.15, 0.0, 0.3, 0.5, 0.0, 0.2, 0.2, 0.0, 0.0),
            Viseme::SS => m(0.08, 0.0, 0.0, 0.0, 0.35, 0.1, 0.0, 0.0, 0.2),
            Viseme::NN => m(0.24, 0.0, 0.0, 0.0, 0.1, 0.0, 0.1, 0.0, 0.0),
            Viseme::RR => m(0.15, 0.0, 0.3, 0.3, 0.0, 0.0, 0.0, 0.0, 0.0),
            Viseme::AA => m(0.85, 0.0, 0.0, 0.0, 0.1, 0.1, 0.3, 0.0, 0.0),
            Viseme::E => m(0.5, 0.0, 0.0, 0.0, 0.4, 0.0, 0.2, 0.0, 0.2),
            Viseme::I => m(0.28, 0.0, 0.0, 0.0, 0.45, 0.0, 0.0, 0.0, 0.35),
            Viseme::O => m(0.6, 0.0, 0.2, 0.6, 0.0, 0.0, 0.0, 0.0, 0.0),
            Viseme::U => m(0.15, 0.0, 0.75, 0.35, 0.0, 0.0, 0.0, 0.0, 0.0),
        }
    }

    /// How strongly it holds its shape against its neighbours': lips that must close or
    /// round dominate; tongue sounds the lips don't show give way.
    fn dominance(self) -> f32 {
        match self {
            Viseme::PP | Viseme::FF => 1.6,
            Viseme::U | Viseme::CH | Viseme::O => 1.6,
            Viseme::AA | Viseme::E | Viseme::I | Viseme::RR => 1.0,
            Viseme::SS | Viseme::TH => 0.8,
            Viseme::Sil => 0.7,
            Viseme::DD | Viseme::NN | Viseme::KK => 0.35,
        }
    }

    /// How fast its pull falls off away from it, 1/s: rounded and pushed-out lips start
    /// early and end late (JALI's 150 ms against 120 ms).
    fn falloff(self) -> f32 {
        match self {
            Viseme::U | Viseme::O | Viseme::CH => 0.75 * FALLOFF,
            _ => FALLOFF,
        }
    }

    /// Its length in connected speech, s.
    fn length(self) -> f32 {
        match self {
            Viseme::Sil => 0.05,
            Viseme::PP | Viseme::DD | Viseme::KK => 0.065,
            Viseme::NN | Viseme::RR => 0.07,
            Viseme::FF | Viseme::TH | Viseme::SS | Viseme::CH => 0.09,
            Viseme::AA | Viseme::O => 0.12,
            Viseme::E | Viseme::I | Viseme::U => 0.1,
        }
    }

    pub fn is_vowel(self) -> bool {
        matches!(
            self,
            Viseme::AA | Viseme::E | Viseme::I | Viseme::O | Viseme::U
        )
    }
}

/// One sound of a line: its mouth from `start` to `end`, s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub viseme: Viseme,
    pub start: f32,
    pub end: f32,
    /// How much this sound is stressed (1 normal, more on stressed words).
    pub stress: f32,
}

/// A stressed word: when it is said (its first vowel's start, s) and how strongly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beat {
    pub at: f32,
    pub strength: f32,
}

/// A line as timed sounds: the mouth track, the stressed words (where heads nod and hands
/// beat) and the phrase ends (where a speaker pauses and a listener may nod).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub segments: Vec<Segment>,
    pub beats: Vec<Beat>,
    /// Ends of phrases: (time, whether the line ends there as a question).
    pub phrase_ends: Vec<(f32, bool)>,
    /// Phrase starts with the phrase's first words (for gestures that fit the words).
    pub phrases: Vec<(f32, f32, String)>,
    pub duration: f32,
}

/// How much sooner the lips move than the sound they make, s (lips lead the voice).
pub const LEAD: f32 = 0.04;
/// Pauses, s.
const COMMA: f32 = 0.22;
const STOP: f32 = 0.42;
/// Beats closer together than this are merged, s.
const BEAT_SPACING: f32 = 0.85;
/// How far a sound's pull reaches into its neighbours (larger = more coarticulation), 1/s.
const FALLOFF: f32 = 28.0;

/// Common words said unstressed in a phrase.
const FUNCTION_WORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "of", "to", "in", "on", "at", "by", "for", "with", "is",
    "am", "are", "was", "were", "be", "it", "its", "i", "you", "he", "she", "we", "they", "me",
    "him", "her", "us", "them", "my", "your", "his", "our", "their", "that", "this", "as", "so",
    "if", "do", "did", "has", "have", "had", "not", "no", "from", "up", "will", "would", "can",
    "could", "there",
];

fn is_function_word(w: &str) -> bool {
    FUNCTION_WORDS.contains(&w)
}

/// The sounds of a word, by English spelling rules.
pub fn word_visemes(word: &str) -> Vec<Viseme> {
    use Viseme::*;
    let w: Vec<char> = word
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let n = w.len();
    let vowel = |c: char| matches!(c, 'a' | 'e' | 'i' | 'o' | 'u');
    let at = |i: usize| w.get(i).copied().unwrap_or(' ');
    // A final "e" after a consonant is silent in words longer than "be" and "the", and makes
    // the vowel before it long ("make", "time", "home").
    let silent_e = n > 2
        && at(n - 1) == 'e'
        && !vowel(at(n - 2))
        && at(n - 2) != 'l'
        && w[..n - 2].iter().any(|&c| vowel(c));
    let magic = |i: usize| silent_e && i + 2 == n - 1 && !vowel(at(i + 1));
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let c = at(i);
        let next = at(i + 1);
        let two: String = [c, next].iter().collect();
        let three: String = [c, next, at(i + 2)].iter().collect();
        if silent_e && i == n - 1 {
            break;
        }
        let (sounds, step): (&[Viseme], usize) = match three.as_str() {
            "igh" => (&[AA, I], 3),
            "tch" => (&[CH], 3),
            "ough" => (&[O], 4),
            _ => match two.as_str() {
                "th" => (&[TH], 2),
                "sh" | "ch" => (&[CH], 2),
                "ph" => (&[FF], 2),
                "wh" => (&[U], 2),
                "ck" => (&[KK], 2),
                "ng" => (&[NN, KK], 2),
                "qu" => (&[KK, U], 2),
                "gh" if i == 0 => (&[KK], 2),
                "gh" => (&[], 2),
                "oo" => (&[U], 2),
                "ee" | "ea" | "ie" | "ey" => (&[I], 2),
                "ou" | "ow" => (&[AA, U], 2),
                "oa" => (&[O], 2),
                "oi" | "oy" => (&[O, I], 2),
                "ai" | "ay" | "ei" => (&[E, I], 2),
                "au" | "aw" => (&[O], 2),
                "er" | "ir" | "ur" if !vowel(at(i + 2)) => (&[RR], 2),
                "ar" if !vowel(at(i + 2)) => (&[AA, RR], 2),
                "or" if !vowel(at(i + 2)) => (&[O, RR], 2),
                "ll" | "ss" | "tt" | "pp" | "mm" | "nn" | "dd" | "ff" | "bb" | "gg" | "rr"
                | "zz" | "cc" => (&[], 1),
                _ => (&[], 0),
            },
        };
        if step > 0 {
            out.extend_from_slice(sounds);
            i += step;
            continue;
        }
        let sound: &[Viseme] = match c {
            'b' | 'm' | 'p' => &[PP],
            'f' | 'v' => &[FF],
            't' | 'd' => &[DD],
            'n' | 'l' => &[NN],
            's' | 'z' => &[SS],
            'c' if matches!(next, 'e' | 'i' | 'y') => &[SS],
            'c' | 'k' | 'g' | 'q' => &[KK],
            'x' => &[KK, SS],
            'j' => &[CH],
            'r' => &[RR],
            'w' => &[U],
            'y' if i == 0 => &[I],
            'y' => &[I],
            'h' => &[],
            'a' if magic(i) => &[E, I],
            'a' => &[AA],
            'e' => &[E],
            'i' if magic(i) => &[AA, I],
            'i' => &[I],
            'o' if magic(i) => &[O, U],
            'o' => &[O],
            'u' if magic(i) => &[I, U],
            'u' => &[U],
            _ => &[],
        };
        out.extend_from_slice(sound);
        i += 1;
    }
    out
}

/// A line's track. `duration` > 0 stretches or squeezes the natural timing to fit it (a
/// voice line's length); `pace` scales the natural timing otherwise (1 = normal).
pub fn track(text: &str, duration: f32, pace: f32) -> Track {
    let mut t = Track::default();
    let mut now = 0.0f32;
    let mut phrase_start: Option<(f32, String)> = None;
    let words: Vec<&str> = text.split_whitespace().collect();
    let pace = pace.clamp(0.4, 2.5);
    for (k, raw) in words.iter().enumerate() {
        let clean: String = raw
            .chars()
            .filter(|c| c.is_ascii_alphabetic() || *c == '\'')
            .collect::<String>()
            .to_ascii_lowercase();
        let visemes = word_visemes(&clean);
        let vowels = visemes.iter().filter(|v| v.is_vowel()).count();
        let shouted = raw.chars().filter(|c| c.is_ascii_alphabetic()).count() > 1
            && raw
                .chars()
                .filter(|c| c.is_ascii_alphabetic())
                .all(|c| c.is_ascii_uppercase());
        let last_of_phrase = raw.ends_with([',', '.', '!', '?', ';', ':'])
            || raw.ends_with('—')
            || k + 1 == words.len();
        // Content words carry the stress; long words, shouted words and the last word of an
        // exclamation more so.
        let mut stress = if is_function_word(&clean) || clean.is_empty() {
            0.0
        } else {
            0.6 + 0.12 * (vowels.min(4) as f32)
        };
        if shouted || (last_of_phrase && raw.ends_with('!')) {
            stress += 0.6;
        }
        if phrase_start.is_none() && !visemes.is_empty() {
            phrase_start = Some((now, String::new()));
        }
        if let Some((_, words)) = phrase_start.as_mut()
            && words.split_whitespace().count() < 4
        {
            if !words.is_empty() {
                words.push(' ');
            }
            words.push_str(&clean);
        }
        let mut first_vowel = true;
        for (j, v) in visemes.iter().enumerate() {
            let mut len = v.length() / pace;
            let stressed_vowel = v.is_vowel() && first_vowel && stress > 0.0;
            if stressed_vowel {
                len *= 1.0 + 0.35 * stress.min(1.5);
                // Beats (nods, brows, hand strokes) come no closer than about 0.9 s: in a
                // run of them people space their strokes so.
                if t.beats.last().is_none_or(|b| now - b.at > BEAT_SPACING) {
                    t.beats.push(Beat {
                        at: now,
                        strength: stress,
                    });
                } else if let Some(b) = t.beats.last_mut()
                    && stress > b.strength + 0.3
                {
                    *b = Beat {
                        at: now,
                        strength: stress,
                    };
                }
            }
            if v.is_vowel() {
                first_vowel = false;
            }
            // Phrase-final lengthening.
            if last_of_phrase && j + 2 >= visemes.len() {
                len *= 1.3;
            }
            t.segments.push(Segment {
                viseme: *v,
                start: now,
                end: now + len,
                // Destressed little words open about half as wide as stressed ones.
                stress: if v.is_vowel() {
                    0.55 + 0.35 * stress.min(1.4)
                } else {
                    1.0
                },
            });
            now += len;
        }
        let pause = if raw.ends_with(['.', '!', '?']) || raw.ends_with("...") {
            STOP
        } else if raw.ends_with([',', ';', ':']) || raw.ends_with('—') {
            COMMA
        } else {
            0.0
        };
        if last_of_phrase {
            let question = raw.ends_with('?');
            t.phrase_ends.push((now, question));
            if let Some((start, words)) = phrase_start.take() {
                t.phrases.push((start, now, words));
            }
        }
        if pause > 0.0 && k + 1 < words.len() {
            t.segments.push(Segment {
                viseme: Viseme::Sil,
                start: now,
                end: now + pause / pace,
                stress: 1.0,
            });
            now += pause / pace;
        }
    }
    let natural = now.max(1e-3);
    if duration > 0.0 {
        let k = duration / natural;
        for s in &mut t.segments {
            s.start *= k;
            s.end *= k;
        }
        for b in &mut t.beats {
            b.at *= k;
        }
        for p in &mut t.phrase_ends {
            p.0 *= k;
        }
        for p in &mut t.phrases {
            p.0 *= k;
            p.1 *= k;
        }
        t.duration = duration;
    } else {
        t.duration = natural;
    }
    t
}

impl Track {
    /// The mouth at `t` s into the line: each sound's shape weighted by its dominance, which
    /// falls off away from the sound (`LEAD` earlier than the voice). Lips that must close
    /// ("m", "b", "p") close fully in the middle of their sound whatever surrounds them.
    pub fn mouth(&self, t: f32) -> Mouth {
        let t = t + LEAD;
        if self.segments.is_empty() || t < -0.15 || t > self.duration + 0.25 {
            return Mouth::default();
        }
        let mut sum = Mouth::default();
        let mut total = 0.0f32;
        // Silence before the first sound and after the last.
        let edge = |d: f32| 0.7 * (-FALLOFF * d.max(0.0)).exp();
        let first = self.segments[0].start;
        let last = self.segments.last().map_or(0.0, |s| s.end);
        for (d, w) in [(first - t, edge(t - first)), (t - last, edge(last - t))] {
            if d > 0.0 {
                sum = sum.add(Viseme::Sil.mouth().scaled(w));
                total += w;
            }
        }
        // Only sounds near `t` matter.
        let from = self
            .segments
            .partition_point(|s| s.end < t - 0.3)
            .saturating_sub(1);
        let mut closing = 0.0f32;
        for s in self.segments[from..].iter() {
            if s.start > t + 0.3 {
                break;
            }
            let mid = 0.5 * (s.start + s.end);
            let half = 0.5 * (s.end - s.start);
            let d = ((t - mid).abs() - half * 0.6).max(0.0);
            let w = s.viseme.dominance() * (-s.viseme.falloff() * d).exp();
            sum = sum.add(s.viseme.mouth().scaled(w * s.stress));
            total += w;
            if s.viseme == Viseme::PP {
                let core = 1.0 - ((t - mid).abs() / half.max(1e-3)).min(1.0);
                closing = closing.max(core);
            }
        }
        if total <= 1e-6 {
            return Mouth::default();
        }
        let mut m = sum.scaled(1.0 / total);
        if closing > 0.0 {
            m.jaw *= 1.0 - closing;
            m.press = m.press.max(closing * 0.9);
            m.stretch *= 1.0 - closing;
            m.lower_down *= 1.0 - closing;
        }
        m
    }

    /// How much the voice is going at `t` (0 in pauses, 1 mid-word), for breathing and the
    /// head's energy.
    pub fn voiced(&self, t: f32) -> f32 {
        let i = self.segments.partition_point(|s| s.end < t);
        self.segments
            .get(i)
            .filter(|s| s.start <= t && s.viseme != Viseme::Sil)
            .map_or(0.0, |_| 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_becomes_the_sounds_the_lips_show() {
        use Viseme::*;
        assert_eq!(word_visemes("map"), vec![PP, AA, PP]);
        assert_eq!(word_visemes("the"), vec![TH, E]);
        assert_eq!(word_visemes("make"), vec![PP, E, I, KK]);
        assert_eq!(word_visemes("food"), vec![FF, U, DD]);
        assert_eq!(word_visemes("night"), vec![NN, AA, I, DD]);
        assert_eq!(word_visemes("shall"), vec![CH, AA, NN]);
    }

    #[test]
    fn lips_close_on_m_and_open_on_a() {
        let t = track("Mama.", 0.0, 1.0);
        let m = t.segments[0];
        let a = t.segments[1];
        let closed = t.mouth(0.5 * (m.start + m.end) - LEAD);
        let open = t.mouth(0.5 * (a.start + a.end) - LEAD);
        assert!(closed.press > 0.8 && closed.jaw < 0.05, "{closed:?}");
        assert!(open.jaw > 0.35 && open.press < 0.2, "{open:?}");
    }

    #[test]
    fn a_line_takes_as_long_as_its_words_and_pauses_at_stops() {
        let t = track("Back again? Come in, sit down.", 0.0, 1.0);
        assert!(t.duration > 1.4 && t.duration < 3.2, "{}", t.duration);
        assert_eq!(t.phrase_ends.len(), 3);
        assert!(t.phrase_ends[0].1, "a question");
        assert!(!t.beats.is_empty());
        let fitted = track("Back again? Come in, sit down.", 4.0, 1.0);
        assert!((fitted.duration - 4.0).abs() < 1e-4);
        assert!(fitted.segments.last().unwrap().end <= 4.0 + 1e-3);
    }

    #[test]
    fn rounded_sounds_round_the_lips() {
        let t = track("Who, you?", 0.0, 1.0);
        let u = t
            .segments
            .iter()
            .find(|s| s.viseme == Viseme::U)
            .copied()
            .unwrap();
        let m = t.mouth(0.5 * (u.start + u.end) - LEAD);
        assert!(m.pucker > 0.5, "{m:?}");
    }
}
