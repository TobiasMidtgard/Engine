//! A long recording played as it decodes: music and voiced lines. The compressed file stays in
//! memory (a few MB for a four-minute track) and is decoded a packet at a time on the audio
//! thread as the mixer asks for it, so nothing is decoded up front and no file is read while
//! the sound plays. Ogg Vorbis (what the fetched recordings are).
//!
//! The mixer plays it at its own rate: start it with `pitch` = [`OggStream::sample_rate`] /
//! the mixer's sample rate.

use std::io::Cursor;
use std::sync::Arc;

use lewton::inside_ogg::OggStreamReader;

use crate::Sound;

/// Bytes shared between the loader and every voice playing them.
#[derive(Clone)]
struct Bytes(Arc<[u8]>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// An Ogg Vorbis file decoded as it plays, optionally looping between two points.
pub struct OggStream {
    bytes: Arc<[u8]>,
    reader: Option<OggStreamReader<Cursor<Bytes>>>,
    channels: usize,
    rate: u32,
    /// Decoded, interleaved, not yet handed out.
    pending: Vec<f32>,
    pos: usize,
    /// Frames handed out since the start (or the last loop).
    frame: u64,
    /// Loop from `loop_end` back to `loop_start`, frames; `None` plays once.
    looping: Option<(u64, u64)>,
    /// Frames still to throw away after a seek (the seek lands on a page boundary before it).
    skip: u64,
    /// Linear gain applied while decoding.
    gain: f32,
}

impl OggStream {
    /// Open `bytes` (a whole .ogg file). Fails on anything that isn't Vorbis.
    pub fn new(bytes: Arc<[u8]>) -> Result<Self, String> {
        let reader =
            OggStreamReader::new(Cursor::new(Bytes(bytes.clone()))).map_err(|e| e.to_string())?;
        let channels = reader.ident_hdr.audio_channels.clamp(1, 2) as usize;
        let rate = reader.ident_hdr.audio_sample_rate;
        Ok(Self {
            bytes,
            reader: Some(reader),
            channels,
            rate,
            pending: Vec::new(),
            pos: 0,
            frame: 0,
            looping: None,
            skip: 0,
            gain: 1.0,
        })
    }

    /// Loop between `start` and `end` seconds (`end` ≤ 0 or past the end: the file's end).
    pub fn looping(mut self, start: f32, end: f32) -> Self {
        let r = self.rate as f32;
        let end = if end > start {
            (end * r) as u64
        } else {
            u64::MAX
        };
        self.looping = Some(((start.max(0.0) * r) as u64, end));
        self
    }

    pub fn gain(mut self, gain: f32) -> Self {
        self.gain = gain;
        self
    }

    /// Start `secs` into the file.
    pub fn starting_at(mut self, secs: f32) -> Self {
        self.seek((secs.max(0.0) * self.rate as f32) as u64);
        self
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// Length in seconds (0 if unknown).
    pub fn duration_s(&self) -> f32 {
        Self::duration(&self.bytes)
    }

    /// Length in seconds, from the last page's granule position (0 if unknown).
    pub fn duration(bytes: &[u8]) -> f32 {
        // The last "OggS" page header carries the stream's total samples.
        let Some(at) = bytes.windows(4).rposition(|w| w == b"OggS") else {
            return 0.0;
        };
        if at + 14 > bytes.len() {
            return 0.0;
        }
        let gp = u64::from_le_bytes(bytes[at + 6..at + 14].try_into().unwrap_or_default());
        // The identification header: "\x01vorbis", version (4), channels (1), rate (4).
        let head = &bytes[..bytes.len().min(512)];
        let Some(v) = head.windows(7).position(|w| w == b"\x01vorbis") else {
            return 0.0;
        };
        let Some(r) = head.get(v + 12..v + 16) else {
            return 0.0;
        };
        let rate = u32::from_le_bytes(r.try_into().unwrap_or_default());
        gp as f32 / rate.max(1) as f32
    }

    fn seek(&mut self, frame: u64) {
        self.pending.clear();
        self.pos = 0;
        // Reopen and seek to the page holding `frame`; throw away what comes before it.
        let Ok(mut r) = OggStreamReader::new(Cursor::new(Bytes(self.bytes.clone()))) else {
            self.reader = None;
            return;
        };
        let mut landed = 0;
        self.skip = frame;
        if frame > 0 && r.seek_absgp_pg(frame).is_ok() {
            // After a seek, packets decode from the start of the page holding `frame`. The
            // reader knows only the granule position at the end of the page it is in, so read
            // until the next page starts: the packets before it end at the first page's
            // granule, which places all that was read.
            let mut read: Vec<i16> = Vec::new();
            let mut first_page: Option<(u64, usize)> = None;
            while let Ok(Some(p)) = r.read_dec_packet_itl() {
                let gp = r.get_last_absgp();
                match (first_page, gp) {
                    (None, Some(g)) => {
                        read.extend_from_slice(&p);
                        first_page = Some((g, read.len()));
                    }
                    (Some((g0, _)), Some(g)) if g == g0 => {
                        read.extend_from_slice(&p);
                        first_page = Some((g0, read.len()));
                    }
                    (Some(_), _) => {
                        read.extend_from_slice(&p);
                        break;
                    }
                    (None, None) => read.extend_from_slice(&p),
                }
            }
            let placed = first_page.and_then(|(g0, through)| {
                let begins = g0.checked_sub((through / self.channels) as u64)?;
                let from = frame.checked_sub(begins)? as usize * self.channels;
                (from <= read.len()).then_some(from)
            });
            match placed {
                Some(from) => {
                    landed = frame;
                    self.skip = 0;
                    self.pending.extend(
                        read[from..]
                            .iter()
                            .map(|&s| s as f32 / 32_768.0 * self.gain),
                    );
                }
                None => {
                    // Couldn't place it (a target in the first audio page, or the last page):
                    // decode from the start and drop what comes before it instead.
                    let Ok(fresh) = OggStreamReader::new(Cursor::new(Bytes(self.bytes.clone())))
                    else {
                        self.reader = None;
                        return;
                    };
                    r = fresh;
                }
            }
        }
        self.frame = landed;
        self.reader = Some(r);
    }

    /// Decode the next packet into `pending`; false at the end of the file.
    fn decode(&mut self) -> bool {
        let Some(r) = &mut self.reader else {
            return false;
        };
        match r.read_dec_packet_itl() {
            Ok(Some(p)) => {
                let mut p = &p[..];
                if self.skip > 0 {
                    let n = (self.skip as usize * self.channels).min(p.len());
                    self.skip -= (n / self.channels) as u64;
                    self.frame += (n / self.channels) as u64;
                    p = &p[n..];
                }
                self.pending.drain(..self.pos);
                self.pos = 0;
                self.pending
                    .extend(p.iter().map(|&s| s as f32 / 32_768.0 * self.gain));
                true
            }
            _ => {
                self.reader = None;
                false
            }
        }
    }
}

impl Sound for OggStream {
    fn channels(&self) -> usize {
        self.channels
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let ch = self.channels;
        let want = out.len() / ch;
        let mut done = 0;
        while done < want {
            if let Some((start, end)) = self.looping
                && self.frame >= end
            {
                self.seek(start);
            }
            if self.pos >= self.pending.len() && !self.decode() {
                match self.looping {
                    Some((start, _)) if self.frame > start => {
                        self.seek(start);
                        continue;
                    }
                    _ => break,
                }
            }
            let avail = (self.pending.len() - self.pos) / ch;
            let mut n = avail.min(want - done);
            if let Some((_, end)) = self.looping {
                n = n
                    .min((end - self.frame.min(end)) as usize)
                    .max(1)
                    .min(avail);
            }
            out[done * ch..(done + n) * ch]
                .copy_from_slice(&self.pending[self.pos..self.pos + n * ch]);
            self.pos += n * ch;
            self.frame += n as u64;
            done += n;
        }
        done
    }

    fn set_param(&mut self, name: &str, value: f32) {
        if name == "gain" {
            self.gain = value.max(0.0);
        }
    }
}

/// A sound played at another sample rate (a 44.1 kHz recording inside a 48 kHz sound):
/// cubic Hermite interpolation, stereo or mono as the source.
pub struct Resampled<S: Sound> {
    inner: S,
    ch: usize,
    /// Source frames per output frame.
    step: f64,
    pos: f64,
    hist: [[f32; 4]; 2],
    buf: Vec<f32>,
    have: usize,
    at: usize,
    ended: bool,
}

impl<S: Sound> Resampled<S> {
    pub fn new(inner: S, from_hz: f32, to_hz: f32) -> Self {
        let ch = inner.channels().clamp(1, 2);
        Self {
            inner,
            ch,
            step: from_hz as f64 / to_hz.max(1.0) as f64,
            pos: 0.0,
            hist: [[0.0; 4]; 2],
            buf: vec![0.0; 512 * ch],
            have: 0,
            at: 0,
            ended: false,
        }
    }

    fn next_frame(&mut self) -> bool {
        if self.at >= self.have {
            if self.ended {
                return false;
            }
            let n = self.inner.fill(&mut self.buf);
            self.have = n;
            self.at = 0;
            if n * self.ch < self.buf.len() {
                self.ended = true;
            }
            if n == 0 {
                return false;
            }
        }
        for c in 0..2 {
            let x = self.buf[self.at * self.ch + c.min(self.ch - 1)];
            self.hist[c].copy_within(1.., 0);
            self.hist[c][3] = x;
        }
        self.at += 1;
        true
    }
}

impl<S: Sound> Sound for Resampled<S> {
    fn channels(&self) -> usize {
        self.ch
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let frames = out.len() / self.ch;
        for i in 0..frames {
            while self.pos >= 1.0 {
                self.pos -= 1.0;
                if !self.next_frame() {
                    return i;
                }
            }
            let t = self.pos as f32;
            for c in 0..self.ch {
                let h = &self.hist[c];
                out[i * self.ch + c] = crate::dsp::hermite(h[0], h[1], h[2], h[3], t);
            }
            self.pos += self.step;
        }
        frames
    }

    fn set_param(&mut self, name: &str, value: f32) {
        self.inner.set_param(name, value);
    }
}
