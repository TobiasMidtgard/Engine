//! Recorded animal calls: cuts of fetched field recordings (`assets/audio/animals.json`, files
//! in `assets/manifests/audio.toml`), played in place of the synthesized call
//! ([`crate::animal`]) for the species and calls that have them. A call with no recording, or
//! whose recording isn't fetched or loaded yet, stays synthesized.
//!
//! Each cut is one utterance (a howl, a bleat, a string of barks) found in the recording by
//! its loudness, trimmed with a short pad, and measured: it plays at the loudness of the
//! synthesized call it replaces, so recorded and synthesized calls sit at one level.

use std::sync::{Arc, OnceLock};

use serde::Deserialize;

use crate::dsp::Biquad;
use crate::mixer::Sound;
use crate::recordings::Recording;
use crate::stream::{OggStream, Resampled};

/// One recording and the utterances cut from it.
#[derive(Debug, Clone, Deserialize)]
pub struct TakeFile {
    pub species: String,
    /// The calls it stands for ("howl"; "bellow", "roar"; ...).
    pub calls: Vec<String>,
    /// Path under the asset root.
    pub file: String,
    /// High-pass the cuts play through, Hz (0: none): wind or traffic rumble under the
    /// animal. `rms` is measured through it.
    #[serde(default)]
    pub highpass_hz: f32,
    /// Utterances: start and end, seconds, and RMS over the utterance (linear, all channels).
    pub cuts: Vec<Cut>,
}

impl TakeFile {
    /// Its path under the asset root, as [`crate::recordings::Recordings`] loads it (`file`
    /// is under the fetched folder, as the manifest names it).
    pub fn path(&self) -> String {
        format!("fetched/{}", self.file)
    }
}

/// One utterance in a recording.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Cut {
    pub start: f32,
    pub end: f32,
    pub rms: f32,
}

#[derive(Deserialize)]
struct TakesJson {
    files: Vec<TakeFile>,
}

/// Every recorded call (`assets/audio/animals.json`).
pub fn all() -> &'static [TakeFile] {
    static ALL: OnceLock<Vec<TakeFile>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str::<TakesJson>(include_str!("../../../assets/audio/animals.json"))
            .map(|t| t.files)
            .unwrap_or_else(|e| {
                engine_core::log::error!("audio: assets/audio/animals.json: {e}");
                Vec::new()
            })
    })
}

/// The recordings of `species` making `call` (case-insensitive).
pub fn files_for(species: &str, call: &str) -> Vec<&'static TakeFile> {
    all()
        .iter()
        .filter(|f| {
            f.species.eq_ignore_ascii_case(species)
                && f.calls.iter().any(|c| c.eq_ignore_ascii_case(call))
        })
        .collect()
}

/// Every (file, cut) of `species` making `call`, in a stable order.
pub fn cuts_for(species: &str, call: &str) -> Vec<(&'static TakeFile, Cut)> {
    files_for(species, call)
        .into_iter()
        .flat_map(|f| f.cuts.iter().map(move |c| (f, *c)))
        .collect()
}

/// Fade out at a cut's end, seconds ...
const EDGE_S: f32 = 0.04;
/// ... and in at its start: short, so the attack of a hit (cuts start a few milliseconds
/// before it) is kept, long enough not to click.
const EDGE_IN_S: f32 = 0.002;

/// One cut of a recording, mono (a stereo recording is folded down), played `pitch` times
/// faster than recorded, at `gain`, with short fades at its ends.
pub struct TakeSound {
    inner: Resampled<OggStream>,
    ch: usize,
    buf: Vec<f32>,
    gain: f32,
    highpass: Option<Biquad>,
    /// Output frames written, the cut's length and the fades', in output frames.
    at: u64,
    len: u64,
    edge: u64,
    edge_in: u64,
}

impl TakeSound {
    /// `cut` of `rec` at the mixer's rate `fs`. `None` if the file doesn't decode.
    pub fn new(fs: f32, rec: &Recording, cut: Cut, pitch: f32, gain: f32) -> Option<Self> {
        Self::filtered(fs, rec, cut, pitch, gain, 0.0)
    }

    /// [`TakeSound::new`] through a high-pass at `highpass_hz` (0: none; it moves with the
    /// pitch, as the recording does).
    pub fn filtered(
        fs: f32,
        rec: &Recording,
        cut: Cut,
        pitch: f32,
        gain: f32,
        highpass_hz: f32,
    ) -> Option<Self> {
        let pitch = pitch.clamp(0.5, 2.0);
        let stream = OggStream::new(Arc::clone(&rec.bytes))
            .ok()?
            .starting_at(cut.start);
        let inner = Resampled::new(stream, rec.rate as f32 * pitch, fs);
        let ch = inner.channels();
        let len = (((cut.end - cut.start).max(0.05) / pitch) * fs) as u64;
        Some(Self {
            inner,
            ch,
            buf: Vec::new(),
            gain,
            highpass: (highpass_hz > 0.0)
                .then(|| Biquad::highpass(fs, (highpass_hz * pitch).min(0.45 * fs), 0.7)),
            at: 0,
            len,
            edge: ((EDGE_S * fs) as u64).min(len / 2).max(1),
            edge_in: ((EDGE_IN_S * fs) as u64).min(len / 2).max(1),
        })
    }

    /// Length, seconds at `fs`.
    pub fn secs(&self, fs: f32) -> f32 {
        self.len as f32 / fs
    }
}

impl Sound for TakeSound {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        let want = (out.len() as u64).min(self.len.saturating_sub(self.at)) as usize;
        if want == 0 {
            return 0;
        }
        self.buf.resize(want * self.ch, 0.0);
        let got = self.inner.fill(&mut self.buf);
        let fold = 1.0 / self.ch as f32;
        for (i, o) in out.iter_mut().enumerate().take(got) {
            let mut s: f32 = self.buf[i * self.ch..(i + 1) * self.ch].iter().sum::<f32>() * fold;
            if let Some(h) = &mut self.highpass {
                s = h.process(s);
            }
            let k = self.at + i as u64;
            let ramp = (k as f32 / self.edge_in as f32)
                .min((self.len - 1 - k) as f32 / self.edge as f32)
                .min(1.0);
            *o = s * self.gain * ramp;
        }
        self.at += got as u64;
        if got < want {
            // The recording ended early.
            self.at = self.len;
        }
        got
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_reads_and_every_cut_is_sane() {
        assert!(!all().is_empty());
        for f in all() {
            // (The rooks' caws are the birdsong's crows, under audio/nature/birds/.)
            assert!(f.file.starts_with("audio/"), "{}", f.file);
            assert!(!f.cuts.is_empty(), "{} has no cuts", f.file);
            for c in &f.cuts {
                assert!(c.end > c.start + 0.1 && c.rms > 0.0, "{}: {c:?}", f.file);
            }
        }
        assert!(!cuts_for("Wolf", "HOWL").is_empty());
        assert!(cuts_for("wolf", "bleat").is_empty());
    }

    #[test]
    fn every_wild_bird_alarm_has_real_calls() {
        // The NPC module's birds and their alarms (`npc::birds`), and the harbour gulls.
        for (species, call) in [
            ("rook", "caw"),
            ("raven", "kronk"),
            ("mallard", "quack"),
            ("gull", "kek"),
            ("heron", "croak"),
            ("grouse", "go_back"),
        ] {
            let n = cuts_for(species, call).len();
            assert!(n >= 6, "{species} {call}: {n} cuts");
        }
    }

    #[test]
    fn every_wild_beast_and_horse_has_real_calls() {
        // `npc::wildlife`'s calls, and the RPG's ridden horses' snorts.
        for (species, call) in [
            ("horse", "whinny"),
            ("horse", "nicker"),
            ("horse", "snort"),
            ("boar", "grunt"),
            ("boar", "squeal"),
            ("bear", "growl"),
            ("fox", "bark"),
            ("fox", "scream"),
        ] {
            let n = cuts_for(species, call).len();
            assert!(n >= 6, "{species} {call}: {n} cuts");
        }
        assert!(!cuts_for("bear", "huff").is_empty());
    }

    /// Starting a recording partway lands on the very sample decoding from the start reaches
    /// (it once landed up to a quarter second early, or on silence inside the first page).
    #[test]
    fn starting_partway_lands_on_the_sample() {
        let root =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fetched");
        let Ok(bytes) = std::fs::read(root.join("audio/animals/sheep/zachrau_362283.ogg")) else {
            return;
        };
        let bytes: Arc<[u8]> = bytes.into();
        let mut whole = OggStream::new(bytes.clone()).unwrap();
        let ch = whole.channels();
        let mut all = vec![0.0f32; 48_000 * ch * 16];
        let n = whole.fill(&mut all);
        all.truncate(n * ch);
        for start in [0.04f32, 0.5, 2.08, 5.0, 9.1, 12.5] {
            let mut s = OggStream::new(bytes.clone()).unwrap().starting_at(start);
            let mut got = vec![0.0f32; 4_800 * ch];
            assert_eq!(s.fill(&mut got), 4_800);
            let at = (start * 48_000.0) as usize * ch;
            assert_eq!(&got[..], &all[at..at + got.len()], "start {start}");
        }
    }

    /// Every cut plays sound from its start (a cut starting inside the file's first page once
    /// played silence), at the level asked for. Needs the recordings fetched; skips without.
    #[test]
    fn cuts_play_at_the_level_asked() {
        let root =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fetched");
        for f in all() {
            let Ok(bytes) = std::fs::read(root.join(&f.file)) else {
                continue;
            };
            let rec = Recording::from_bytes(bytes.into()).unwrap();
            for c in &f.cuts {
                let mut t =
                    TakeSound::filtered(48_000.0, &rec, *c, 1.0, 0.1 / c.rms, f.highpass_hz)
                        .unwrap();
                let mut out = vec![0.0; (t.secs(48_000.0) * 48_000.0) as usize];
                let n = t.fill(&mut out);
                assert!(n + 10 >= out.len(), "{} at {}: {n} frames", f.file, c.start);
                let rms = (out.iter().map(|v| v * v).sum::<f32>() / n as f32).sqrt();
                assert!(
                    (rms / 0.1 - 1.0).abs() < 0.12,
                    "{} at {}: rms {rms}",
                    f.file,
                    c.start
                );
            }
        }
    }
}
