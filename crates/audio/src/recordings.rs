//! Fetched recordings (`fetched/audio/…`, see `assets/manifests/audio.toml`) loaded off the
//! frame: the file is read and measured on a worker thread, then kept in memory compressed
//! and decoded as it plays ([`OggStream`]). A recording that isn't fetched is reported once
//! and the sound that wanted it falls back to synthesis alone.
//!
//! Each recording's loudness is measured when it loads (RMS over its first
//! [`MEASURE_SECS`]), so a layer can be set to a level instead of to a gain that only fits
//! the one file it was tuned on.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use engine_core::prelude::*;
use lewton::inside_ogg::OggStreamReader;

use crate::stream::{OggStream, Resampled};

/// How much of a recording is decoded to measure its loudness, seconds.
pub const MEASURE_SECS: f32 = 20.0;

/// A fetched recording, loaded and measured.
#[derive(Clone)]
pub struct Recording {
    pub bytes: Arc<[u8]>,
    /// RMS over the first [`MEASURE_SECS`] (all channels), linear.
    pub rms: f32,
    /// Length, seconds.
    pub secs: f32,
    pub rate: u32,
    pub channels: usize,
}

impl Recording {
    /// Read and measure `bytes` (a whole .ogg file).
    pub fn from_bytes(bytes: Arc<[u8]>) -> Option<Self> {
        let secs = OggStream::duration(&bytes);
        let mut r = OggStreamReader::new(std::io::Cursor::new(bytes.to_vec())).ok()?;
        let rate = r.ident_hdr.audio_sample_rate;
        let channels = r.ident_hdr.audio_channels.clamp(1, 2) as usize;
        let want = (MEASURE_SECS * rate as f32) as usize * channels;
        let (mut sum, mut n) = (0.0f64, 0usize);
        while n < want {
            let Ok(Some(p)) = r.read_dec_packet_itl() else {
                break;
            };
            for s in &p {
                let x = *s as f64 / 32_768.0;
                sum += x * x;
            }
            n += p.len();
        }
        if n == 0 {
            return None;
        }
        Some(Self {
            bytes,
            rms: (sum / n as f64).sqrt() as f32,
            secs,
            rate,
            channels,
        })
    }

    /// Played at the mixer's rate `fs`, looping from `loop_from` seconds (`None`: once),
    /// starting `start` seconds in.
    pub fn open(
        &self,
        fs: f32,
        start: f32,
        loop_from: Option<f32>,
    ) -> Option<Resampled<OggStream>> {
        let mut s = OggStream::new(self.bytes.clone()).ok()?;
        if let Some(from) = loop_from {
            s = s.looping(from, 0.0);
        }
        if start > 0.0 {
            s = s.starting_at(start);
        }
        Some(Resampled::new(s, self.rate as f32, fs))
    }

    /// The gain that plays it at RMS `rms`.
    pub fn gain_for(&self, rms: f32) -> f32 {
        rms / self.rms.max(1e-5)
    }
}

/// Every recording asked for, by path under the asset root.
#[derive(Resource)]
pub struct Recordings {
    cache: HashMap<String, Option<Recording>>,
    loading: Vec<String>,
    tx: Sender<(String, Option<Recording>)>,
    rx: Receiver<(String, Option<Recording>)>,
    root: Option<PathBuf>,
}

impl Default for Recordings {
    fn default() -> Self {
        let (tx, rx) = unbounded();
        Self {
            cache: HashMap::new(),
            loading: Vec::new(),
            tx,
            rx,
            root: None,
        }
    }
}

impl Recordings {
    /// Load from `root` (the asset folder) instead of the asset server's.
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: Some(root.into()),
            ..Self::default()
        }
    }

    /// `Some(recording, or None when it isn't fetched)` once loaded; until then `None`, and
    /// the load is started. An empty path is `Some(None)`.
    pub fn get(&mut self, path: &str) -> Option<Option<Recording>> {
        if path.is_empty() {
            return Some(None);
        }
        self.receive();
        if let Some(r) = self.cache.get(path) {
            return Some(r.clone());
        }
        if !self.loading.iter().any(|p| p == path) {
            self.loading.push(path.to_string());
            let full = self.root.clone().unwrap_or_default().join(path);
            let tx = self.tx.clone();
            let key = path.to_string();
            let _ = std::thread::Builder::new()
                .name("audio recording load".into())
                .spawn(move || {
                    let r = std::fs::read(full)
                        .ok()
                        .and_then(|b| Recording::from_bytes(Arc::from(b)));
                    let _ = tx.send((key, r));
                });
        }
        None
    }

    /// The recording if it has loaded, without starting a load.
    pub fn loaded(&mut self, path: &str) -> Option<Recording> {
        self.receive();
        self.cache.get(path).cloned().flatten()
    }

    /// Wait (up to `secs`) for `path` to load: for tests and tools, never on the frame.
    pub fn wait(&mut self, path: &str, secs: f32) -> Option<Recording> {
        let until = std::time::Instant::now() + std::time::Duration::from_secs_f32(secs);
        loop {
            if let Some(r) = self.get(path) {
                return r;
            }
            if std::time::Instant::now() > until {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn receive(&mut self) {
        while let Ok((k, r)) = self.rx.try_recv() {
            self.loading.retain(|p| *p != k);
            if r.is_none() {
                engine_core::log::info!("audio: recording {k} is not fetched; synthesizing");
            }
            self.cache.insert(k, r);
        }
    }
}

/// Point the loader at the asset server's folder once there is one.
pub(crate) fn recordings_root(
    mut recordings: ResMut<Recordings>,
    assets: Option<Res<engine_assets::AssetServer>>,
) {
    if recordings.root.is_none() {
        recordings.root = Some(
            assets
                .map(|a| a.root())
                .unwrap_or_else(|| PathBuf::from("assets")),
        );
    }
}
