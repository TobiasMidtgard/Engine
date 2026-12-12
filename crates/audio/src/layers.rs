//! A synthesized sound with recordings under it: the synthesis follows the game (a fire's
//! size, a wheel's speed, the moment a roof comes down) and the recording brings the detail
//! of the real thing. Each layer can follow one of the sound's parameters through a curve,
//! start some time in (the debris of a collapse lands at the crash) and stop with a fade (the
//! timbers creak only until they break).

use crate::mixer::Sound;

/// A sound with its rumble taken off (a recording's wind and traffic under the part that
/// matters): two second-order high-passes, mono or stereo.
pub struct HighPassed<S: Sound> {
    inner: S,
    filters: Vec<[crate::dsp::Biquad; 2]>,
}

impl<S: Sound> HighPassed<S> {
    pub fn new(inner: S, fs: f32, hz: f32) -> Self {
        let ch = inner.channels().max(1);
        let f = || {
            [
                crate::dsp::Biquad::highpass(fs, hz, 0.54),
                crate::dsp::Biquad::highpass(fs, hz, 1.31),
            ]
        };
        Self {
            inner,
            filters: (0..ch).map(|_| f()).collect(),
        }
    }
}

impl<S: Sound> Sound for HighPassed<S> {
    fn channels(&self) -> usize {
        self.inner.channels()
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let n = self.inner.fill(out);
        let ch = self.filters.len();
        for (i, v) in out[..n * ch].iter_mut().enumerate() {
            let f = &mut self.filters[i % ch];
            let a = f[0].process(*v);
            *v = f[1].process(a);
        }
        n
    }

    fn set_param(&mut self, name: &str, value: f32) {
        self.inner.set_param(name, value);
    }
}

/// A parameter a layer follows, and the curve from its value to the layer's gain.
type Follow = (&'static str, fn(f32) -> f32);

/// One recording (or any sound) under the main one.
pub struct Layer {
    sound: Box<dyn Sound>,
    ch: usize,
    /// Gain before the followed parameter's curve.
    base: f32,
    gain: f32,
    target: f32,
    follow: Option<Follow>,
    /// Frames into the sound it starts, and where it fades out (start, length).
    start: u64,
    stop: Option<(u64, u64)>,
    ended: bool,
}

impl Layer {
    pub fn new(sound: impl Sound + 'static) -> Self {
        Self::boxed(Box::new(sound))
    }

    pub fn boxed(sound: Box<dyn Sound>) -> Self {
        let ch = sound.channels().clamp(1, 2);
        Self {
            sound,
            ch,
            base: 1.0,
            gain: 1.0,
            target: 1.0,
            follow: None,
            start: 0,
            stop: None,
            ended: false,
        }
    }

    /// Linear gain.
    pub fn gain(mut self, gain: f32) -> Self {
        self.base = gain;
        self.gain = gain;
        self.target = gain;
        self
    }

    /// Scale the gain by `curve(value)` whenever the main sound's `param` is set (eased
    /// over ~0.3 s). Until it is first set the curve isn't applied.
    pub fn follow(mut self, param: &'static str, curve: fn(f32) -> f32) -> Self {
        self.follow = Some((param, curve));
        self
    }

    /// Start `secs` into the sound.
    pub fn from_secs(mut self, secs: f32, fs: f32) -> Self {
        self.start = (secs.max(0.0) * fs) as u64;
        self
    }

    /// Fade out over `fade` seconds from `secs` into the sound, then end.
    pub fn until_secs(mut self, secs: f32, fade: f32, fs: f32) -> Self {
        self.stop = Some(((secs.max(0.0) * fs) as u64, (fade.max(0.001) * fs) as u64));
        self
    }
}

/// The main sound plus its layers. Ends when all of them have.
pub struct Layered {
    main: Box<dyn Sound>,
    ch: usize,
    layers: Vec<Layer>,
    buf: Vec<f32>,
    /// Frames played.
    t: u64,
    main_ended: bool,
    ease: f32,
}

impl Layered {
    pub fn new(main: impl Sound + 'static, fs: f32) -> Self {
        Self::boxed(Box::new(main), fs)
    }

    pub fn boxed(main: Box<dyn Sound>, fs: f32) -> Self {
        let ch = main.channels().clamp(1, 2);
        Self {
            main,
            ch,
            layers: Vec::new(),
            buf: Vec::new(),
            t: 0,
            main_ended: false,
            ease: 1.0 - (-1.0 / (0.3 * fs)).exp(),
        }
    }

    pub fn with(mut self, layer: Layer) -> Self {
        self.layers.push(layer);
        self
    }

    /// Layers under the main sound.
    pub fn layer_count(&self) -> usize {
        self.layers.len()
    }
}

impl Sound for Layered {
    fn channels(&self) -> usize {
        self.ch
    }

    fn fill(&mut self, out: &mut [f32]) -> usize {
        let ch = self.ch;
        let frames = out.len() / ch;
        let mut done = 0;
        if !self.main_ended {
            done = self.main.fill(out);
            if done < frames {
                self.main_ended = true;
            }
        }
        out[done * ch..].fill(0.0);
        let t0 = self.t;
        for l in &mut self.layers {
            if l.ended {
                continue;
            }
            // Where in this block the layer plays.
            let from = l.start.saturating_sub(t0).min(frames as u64) as usize;
            if from >= frames {
                continue;
            }
            let want = frames - from;
            self.buf.resize(want * l.ch, 0.0);
            let got = l.sound.fill(&mut self.buf[..want * l.ch]);
            if got < want {
                l.ended = true;
            }
            for i in 0..got {
                let at = t0 + (from + i) as u64;
                let mut g = {
                    l.gain += (l.target - l.gain) * self.ease;
                    l.gain
                };
                if let Some((s, len)) = l.stop {
                    if at >= s + len {
                        l.ended = true;
                        break;
                    }
                    if at >= s {
                        g *= 1.0 - (at - s) as f32 / len as f32;
                    }
                }
                let o = (from + i) * ch;
                match (l.ch, ch) {
                    (1, 1) => out[o] += self.buf[i] * g,
                    (2, 2) => {
                        out[o] += self.buf[i * 2] * g;
                        out[o + 1] += self.buf[i * 2 + 1] * g;
                    }
                    (1, _) => {
                        out[o] += self.buf[i] * g;
                        out[o + 1] += self.buf[i] * g;
                    }
                    _ => out[o] += 0.5 * (self.buf[i * 2] + self.buf[i * 2 + 1]) * g,
                }
                done = done.max(from + i + 1);
            }
        }
        // Keep going while any layer is still to come.
        let pending = self.layers.iter().any(|l| !l.ended);
        if pending {
            done = frames;
        }
        self.t += done as u64;
        done
    }

    fn set_param(&mut self, name: &str, value: f32) {
        self.main.set_param(name, value);
        for l in &mut self.layers {
            if let Some((p, curve)) = l.follow
                && p == name
            {
                l.target = l.base * curve(value).max(0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A constant, mono or stereo, for `frames` frames.
    struct Dc {
        v: f32,
        ch: usize,
        left: usize,
    }

    impl Sound for Dc {
        fn channels(&self) -> usize {
            self.ch
        }
        fn fill(&mut self, out: &mut [f32]) -> usize {
            let n = (out.len() / self.ch).min(self.left);
            out[..n * self.ch].fill(self.v);
            self.left -= n;
            n
        }
    }

    #[test]
    fn layers_start_late_follow_a_parameter_and_fade_out() {
        let fs = 1_000.0;
        let main = Dc {
            v: 1.0,
            ch: 1,
            left: 1_000,
        };
        let late = Dc {
            v: 0.5,
            ch: 2,
            left: 10_000,
        };
        let mut s = Layered::new(main, fs).with(
            Layer::new(late)
                .gain(2.0)
                .follow("size", |v| v / 10.0)
                .from_secs(0.5, fs)
                .until_secs(1.5, 0.5, fs),
        );
        assert_eq!(s.channels(), 1);
        let mut out = vec![0.0; 3_000];
        let n = s.fill(&mut out);
        // Main alone, then main plus the layer (stereo mixed down to mono, gain 2).
        assert!((out[100] - 1.0).abs() < 1e-6);
        assert!((out[600] - 2.0).abs() < 1e-4, "{}", out[600]);
        // The main sound ended at 1 s; the layer fades out from 1.5 s to 2 s.
        assert!((out[1_200] - 1.0).abs() < 1e-4, "{}", out[1_200]);
        assert!(out[1_750] > 0.2 && out[1_750] < 0.8, "{}", out[1_750]);
        assert_eq!(n, 2_000, "ends once the layer has faded");
        // Following a parameter eases toward the curve.
        let mut s = Layered::new(
            Dc {
                v: 0.0,
                ch: 2,
                left: 100_000,
            },
            fs,
        )
        .with(
            Layer::new(Dc {
                v: 1.0,
                ch: 1,
                left: 100_000,
            })
            .follow("size", |v| v / 10.0),
        );
        s.set_param("size", 5.0);
        let mut out = vec![0.0; 4_000];
        s.fill(&mut out);
        assert!((out[3_998] - 0.5).abs() < 0.01, "{}", out[3_998]);
        assert_eq!(out[3_998], out[3_999], "mono layer on both channels");
    }
}
